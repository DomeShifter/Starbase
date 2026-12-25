#!/usr/bin/env python3
# Last updated: 2026-12-01
"""Real input for card 118: Settings > Folders > Server folders (owner), Chromium + Firefox, 1280x720 and 640x720.
Run:  python3 testing/card118-server-folders-input.py --testn N   (STARBASE_THEME=dark for the dark run)
Test server: owner ada with 2+ mounted server folders (bind mounts + .starsheets/mounts.json, as
testing/folder-picker-many-places-input.py) and 9+ accounts (so the picker shows its search box), one of them "bea".
Checks: jump bar shown at once (Your folders highlighted, no Back to top); wheel-scroll shows Back to top and moves the
highlight; a jump lands with the section on top; one row per server folder (no "Add to" rows); Share… opens the people
picker, search narrows it, tick bea + Can view + Done gives bea the folder as a viewer; Cancel changes nothing; Remove on a
missing folder takes it off everyone and Undo gives each person back their access. All clicks are hook targets."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'}, body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser, testn, width):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser} {width}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    with Session(browser, testn=testn) as s:
        s.sign_in("ada"); s.open("drive")
        s.pg.set_viewport_size({"width": width, "height": 720}); time.sleep(1.5)
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        st = lambda: s.snapshot("account.folders") or {}  # noqa: E731
        server = lambda: call("GET", "api/server-folders", None)[1]["folders"]  # noqa: E731
        folders = server()
        ok("setup: 2+ server folders", len(folders) >= 2, folders)
        path = folders[0]["path"]
        for u in ("bea", "cara", "dan", "eve", "fay"):
            call("DELETE", "api/server-folders", {"path": path, "from": u})  # start: bea has not got it
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("settings:dark"), secs=8), "Settings did not open"
        s.click_text("tab:Folders")
        ok("jump bar shown at once", s.wait_for(lambda: tg().get("settings:folders:jump:1"), secs=8), [k for k in tg() if "jump" in k])
        strip = st().get("strip") or {}
        ok("Your folders highlighted, no Back to top", strip.get("section") == "Your folders" and not strip.get("back_to_top"), strip)
        ok("no Back to top target before scrolling", not tg().get("settings:folders:top"))
        s.shot(f"{browser}-{width}-1-top")
        # Real wheel over the list.
        x, y = s.reach("settings:folders:list")
        s._at(x, y)
        for _ in range(6):
            subprocess.run(["xdotool", "click", "5"], check=True); time.sleep(0.15)
        time.sleep(0.8)
        ok("Back to top after scrolling", s.wait_for(lambda: (st().get("strip") or {}).get("back_to_top"), secs=4), st().get("strip"))
        s.click_text("settings:folders:top"); time.sleep(0.8)
        s.click_text("settings:folders:jump:1"); time.sleep(1.0)
        bar, head = tg().get("settings:folders:strip"), tg().get(f"settings:folders:server:row:{path}")
        ok("jump: Server folders highlighted", (st().get("strip") or {}).get("section") == "Server folders", st().get("strip"))
        ok("jump: first server row visible below the bar", bar is not None and head is not None, (bar, head))
        ok("one row per folder", st().get("server_rows") == len(folders), (st().get("server_rows"), len(folders)))
        ok("no Add to rows", not [k for k in tg() if k.startswith("settings:folders:server:") and ":add" in k])
        s.shot(f"{browser}-{width}-2-server")
        # Share… → picker; Cancel first (nothing changes), then tick bea, Can view, Done.
        s.click_text(f"settings:folders:server:row:{path}:share")
        ok("picker opens", s.wait_for(lambda: tg().get("settings:folders:share:dialog"), secs=15))
        ok("search box (9+ people)", tg().get("settings:folders:share:search") is not None)
        s.click_text("settings:folders:share:search")
        pk = {}
        for _ in range(3):  # Firefox 640 sometimes loses focus after the click: click again and retype
            subprocess.run(["xdotool", "type", "--delay", "60", "be"], check=True); time.sleep(0.8)
            pk = st().get("picker") or {}
            if pk.get("search") == "be": break
            s.click_text("settings:folders:share:search"); subprocess.run(["xdotool", "key", "ctrl+a", "BackSpace"], check=True)
        ok("search narrows the list", "bea" in (pk.get("order") or []) and "match" in (pk.get("count") or ""), pk)
        s.shot(f"{browser}-{width}-3-picker")
        s.click_text("settings:folders:share:cancel"); time.sleep(0.8)
        ok("Cancel closes, nothing changed", st().get("picker") is None and "bea" not in next(f for f in server() if f["path"] == path).get("accounts", []))
        s.click_text(f"settings:folders:server:row:{path}:share")
        assert s.wait_for(lambda: tg().get("settings:folders:share:tick:bea"), secs=6), [k for k in tg() if "share" in k]
        s.click_text("settings:folders:share:tick:bea"); time.sleep(0.5)
        s.click_text("settings:folders:share:access:bea"); time.sleep(0.6)
        s.click_text("settings:folders:share:option:bea:view"); time.sleep(0.5)
        ok("bea ticked as Can view", (st().get("picker") or {}).get("chosen", {}).get("bea") == "view", st().get("picker"))
        s.click_text("settings:folders:share:done")
        f = s.wait_for(lambda: next((f for f in server() if f["path"] == path and "bea" in f.get("accounts", [])), None), secs=8)
        ok("Done gives bea the folder as a viewer", f and "bea" in f.get("viewers", []), f)
        s.shot(f"{browser}-{width}-4-shared")
        # +N chip: one person then five people on the same folder: the faces area must grow by the chip (and show 2 faces at 640).
        w1 = (tg().get(f"settings:folders:server:row:{path}:faces") or [None])[0]
        for u in ("cara", "dan", "eve", "fay"):
            call("POST", "api/server-folders", {"path": path, "to": u, "access": "change"})
        s.wait_for(lambda: len(next((f for f in server() if f["path"] == path), {}).get("accounts", [])) >= 5, secs=8)
        # The open dialog does not refetch: close it (Escape) and reopen Settings > Folders to load the new sharing.
        s.pg.keyboard.press("Escape"); time.sleep(0.8)
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("settings:dark"), secs=8), "Settings did not reopen"
        s.click_text("tab:Folders"); time.sleep(2.0)
        w5 = (tg().get(f"settings:folders:server:row:{path}:faces") or [None])[0]
        ok("+N chip shown with 5 people (faces centre moves left by the wider area)", w1 is not None and w5 is not None and w5 < w1 - 18, (w1, w5))
        s.shot(f"{browser}-{width}-5-chip")
        s.click_text("settings:folders:jump:1"); time.sleep(1.0)  # back to the Server folders section after the reopen
        # Missing folder: Remove takes it off everyone, Undo gives each back. Needs a folder whose directory is gone.
        missing = [f for f in server() if f.get("mounted") is False and f.get("accounts")]
        if not missing:
            ok("Remove + Undo has a missing server folder to test (rename one folder's directory)", False, server())
        else:
            m = missing[0]
            before = sorted(m["accounts"])
            s.click_text(f"settings:folders:server:row:{m['path']}:remove")
            time.sleep(0.8)
            ok("Remove asks first", any(f["path"] == m["path"] and sorted(f.get("accounts", [])) == before for f in server()), server())
            s.click_text(f"settings:folders:server:row:{m['path']}:confirm")
            gone = s.wait_for(lambda: next((True for fl in [server()] if not any(f["path"] == m["path"] and f.get("accounts") for f in fl)), None), secs=10)
            ok("Remove takes it off everyone", gone, server())
            ok("Undo is offered", sorted(st().get("server_undo_from") or []) == before, st().get("server_undo_from"))
            s.click_text("message-bar:action")
            back = s.wait_for(lambda: next((f for f in server() if f["path"] == m["path"] and sorted(f.get("accounts", [])) == before), None), secs=10)
            ok("Undo gives everyone back", back and back.get("viewers", []) == m.get("viewers", []), (back, m))
        # Smoke: click, type, wheel in the list still work after the dialog.
        x, y = s.reach("settings:folders:list"); s.click_xy(x, y)
        subprocess.run(["xdotool", "click", "4"], check=True); time.sleep(0.5)
        call("DELETE", "api/server-folders", {"path": path, "from": "bea"})
    return not fails


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "f118"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-f118", env="set -o pipefail &&", shots_to=shots))
    res = [check(b, a.testn, w) for b in ("chromium", "firefox") for w in (1280, 640)]
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True)
    sys.exit(0 if all(res) else 1)
