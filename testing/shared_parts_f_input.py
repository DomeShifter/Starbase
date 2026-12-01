#!/usr/bin/env python3
"""Real input for shared parts F in Drive (PR #419): loading rows, error page + Try again, the Move to dialog.

Chromium + Firefox, light then dark (the real switch: avatar > Settings > Dark), at 1280, 960 and 640 wide.
Run:  python3 testing/shared_parts_f_input.py --testn N [--browser chromium|firefox|both]
Makes ada/SPF/Src/note.txt, ada/SPF/Src/Inner, ada/SPF/Dest, ada/SPF/Budgets + 30 small files in ada/SPF/Many
(by API). Per theme and width: (1) the file list held back: target page:loading-rows, home.empty None; (2) the
list refused: home.empty == "error" + page:error:retry; unrefused, a click on Try again lists the files;
(3) right-click note.txt > Move to...: the dialog opens inside Src (Move here OFF, the file's own folder), back
arrow goes up to SPF, typing "De" in the search box leaves only Dest, a click on Dest goes inside (Move here
ON), the back arrow comes up again, Cancel closes without moving. Once (light, 1280): Move here inside Dest
moves the file. Smoke: click a file in the long list (selects), wheel-scroll (it moves), type in Drive's
search (filters). Every missing target/key FAILS (no silent passes). Shots: ~/.cache/starbase-shots/spF."""
import argparse
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'},
  body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser, testn):
    fails = []

    def ok(name, cond, detail=""):
        print(("PASS " if cond else "FAIL ") + f"{browser} {name}", "" if cond else detail, flush=True)
        if not cond:
            fails.append(name)

    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in("ada")
        s.open("drive")
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        mv = lambda: s.snapshot("home.move_to") or {}  # noqa: E731
        files = lambda: s.snapshot("home.files") or []  # noqa: E731
        rows = lambda: sorted(k[len("drive:move:row:"):] for k in tg() if k.startswith("drive:move:row:"))  # noqa: E731
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        listing = lambda: call("GET", "api/files", None)[1]["files"]  # noqa: E731
        in_folder = lambda d: [f["name"] for f in listing() if f["folder"] == d]  # noqa: E731
        call("DELETE", "api/folders?path=ada%2FSPF", None)
        for parent, leaf in (("ada", "SPF"), ("ada/SPF", "Src"), ("ada/SPF", "Dest"), ("ada/SPF", "Budgets"),
                             ("ada/SPF/Src", "Inner"), ("ada/SPF", "Many")):
            call("POST", f"api/folders?path={parent.replace('/', '%2F')}&name={leaf}", None)
        up = s.pg.request.post(s.base + "/api/files?folder=ada%2FSPF%2FSrc&name=note.txt&as_is=1", data=b"hello")
        ok("seed note.txt", up.ok, up.status)
        for i in range(30):
            s.pg.request.post(s.base + f"/api/files?folder=ada%2FSPF%2FMany&name=f{i:02}.txt&as_is=1", data=f"x{i}".encode())

        def click(name):
            if name not in tg():
                ok(f"target {name} present", False, sorted(tg())[:20])
                return False
            s.click_text(name)
            return True

        def go_folder(folder):
            s.hook("home:folder", path=folder)
            s.hook("home:refresh")

        def reload_with(handler):
            s.pg.route("**/api/files", handler)
            s.open("drive")

        for theme in ("light", "dark"):
            if theme == "dark":
                s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(0.8)
                s.click_text("account:avatar", button=3)
                ok("Settings opens", s.wait_for(lambda: "settings:dark" in tg(), secs=8), sorted(tg())[:15])
                s.click_text("settings:dark"); s.key("Escape")
            for w in (1280, 960, 640):
                tag = f"{browser}-{theme}-{w}"
                s.pg.set_viewport_size({"width": w, "height": 720}); time.sleep(0.8)
                # (1) loading rows: hold the list request
                held = []
                reload_with(lambda r: held.append(r))
                seen = s.wait_for(lambda: "page:loading-rows" in tg(), secs=15)
                ok(f"{tag} loading rows show", seen and s.snapshot("home.empty") is None, (s.snapshot("home.empty"), sorted(tg())[:10]))
                s.shot(f"{tag}-loading")
                s.pg.unroute("**/api/files")
                for r in held:
                    try:
                        r.continue_()
                    except Exception:  # unroute may already have let a held request through
                        pass
                ok(f"{tag} files load after", s.wait_for(lambda: files() and "page:loading-rows" not in tg(), secs=15), len(files()))
                # (2) error page: refuse the list
                reload_with(lambda r: r.abort())
                ok(f"{tag} error page shows", s.wait_for(lambda: s.snapshot("home.empty") == "error" and "page:error:retry" in tg(), secs=15),
                   (s.snapshot("home.empty"), sorted(tg())[:10]))
                s.shot(f"{tag}-error")
                s.pg.unroute("**/api/files")
                if click("page:error:retry"):
                    ok(f"{tag} Try again lists the files", s.wait_for(lambda: s.snapshot("home.empty") != "error" and files(), secs=15),
                       s.snapshot("home.empty"))
                # (3) the Move dialog
                go_folder("ada/SPF/Src")
                ok(f"{tag} note.txt listed", s.wait_for(lambda: any(f["name"] == "note.txt" and f.get("rect") for f in files()), secs=10),
                   [f["name"] for f in files()])
                r = next((f["rect"] for f in files() if f["name"] == "note.txt"), None)
                if r is None:
                    continue
                s.right_click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
                ok(f"{tag} menu has Move to", s.wait_for(lambda: any(m["label"] == "Move to…" for m in s.snapshot("home.menu") or []), secs=6))
                m = next((m["rect"] for m in s.snapshot("home.menu") or [] if m["label"] == "Move to…"), None)
                if m is None:
                    continue
                s.click_xy((m[0] + m[2]) / 2, (m[1] + m[3]) / 2)
                opened = s.wait_for(lambda: mv().get("crumbs", [])[-1:] == ["Src"] and not mv().get("loading") and "drive:move:dialog" in tg(), secs=10)
                ok(f"{tag} dialog opens inside Src", opened, (mv(), sorted(tg())[:12]))
                if not opened:
                    continue
                ok(f"{tag} rows inside Src", rows() == ["Inner"], rows())
                ok(f"{tag} Move here off in own folder", mv().get("main_on") is False, mv().get("main_on"))
                ok(f"{tag} no New folder in Drive", "drive:move:new-folder" not in tg())
                for t in ("drive:move:search", "drive:move:back", "drive:move:cancel", "drive:move:main", "drive:move:list"):
                    ok(f"{tag} has {t}", t in tg())
                s.shot(f"{tag}-move-src")
                click("drive:move:back")
                ok(f"{tag} back goes up to SPF", s.wait_for(lambda: mv().get("crumbs", [])[-1:] == ["SPF"] and not mv().get("loading"), secs=8), mv().get("crumbs"))
                ok(f"{tag} rows in SPF", s.wait_for(lambda: rows() == ["Budgets", "Dest", "Many", "Src"], secs=5), rows())
                s.shot(f"{tag}-move-spf")
                click("drive:move:search"); s.pg.keyboard.type("De", delay=40)
                ok(f"{tag} search narrows to Dest", s.wait_for(lambda: rows() == ["Dest"], secs=5), rows())
                s.shot(f"{tag}-move-search")
                click("drive:move:row:Dest")
                ok(f"{tag} row click goes inside Dest", s.wait_for(lambda: mv().get("crumbs", [])[-1:] == ["Dest"] and not mv().get("loading"), secs=8), mv().get("crumbs"))
                ok(f"{tag} Move here on in Dest", s.wait_for(lambda: mv().get("main_on") is True, secs=4), mv())
                if theme == "light" and w == 1280:
                    click("drive:move:main")
                    ok(f"{tag} Move here moves the file", s.wait_for(lambda: "note.txt" in in_folder("ada/SPF/Dest"), secs=10), in_folder("ada/SPF/Dest"))
                    ok(f"{tag} gone from Src", "note.txt" not in in_folder("ada/SPF/Src"))
                    fid = next((f["id"] for f in listing() if f["folder"] == "ada/SPF/Dest" and f["name"] == "note.txt"), None)
                    st = call("POST", f"api/files/{fid}/move?folder=ada%2FSPF%2FSrc", None)[0] if fid else 999
                    ok("move back by API", st < 300, st)
                    continue
                click("drive:move:back")
                ok(f"{tag} back up again", s.wait_for(lambda: mv().get("crumbs", [])[-1:] == ["SPF"], secs=8), mv().get("crumbs"))
                click("drive:move:cancel")
                ok(f"{tag} Cancel closes", s.wait_for(lambda: not s.snapshot("home.move_to"), secs=5))
                ok(f"{tag} Cancel did not move", "note.txt" in in_folder("ada/SPF/Src"), in_folder("ada/SPF/Src"))
        # smoke (dark, 1280): click a file in the long list, wheel-scroll it, type in search
        s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(0.8)
        go_folder("ada/SPF/Many")
        ok("smoke: long list shown", s.wait_for(lambda: len(files()) >= 30, secs=10), len(files()))
        f0 = files()[0]["rect"] if files() else None
        ok("smoke: first file has a rect", bool(f0))
        if f0:
            s.click_xy((f0[0] + f0[2]) / 2, (f0[1] + f0[3]) / 2)
            ok("smoke: click selects a file", s.wait_for(lambda: bool(s.snapshot("home.selected")), secs=4), s.snapshot("home.selected"))
            s.pg.mouse.move((f0[0] + f0[2]) / 2, 400); s.pg.mouse.wheel(0, 400); time.sleep(1)
            ok("smoke: wheel scrolls the list", bool(files()) and files()[0]["rect"][1] != f0[1], (f0, files()[:1]))
        if click("drive:search"):
            s.pg.keyboard.type("f07", delay=40)
            ok("smoke: typing in search filters", s.wait_for(lambda: [f["name"] for f in files()] == ["f07.txt"], secs=6), [f["name"] for f in files()][:5])
        call("DELETE", "api/folders?path=ada%2FSPF", None)
    print(browser, "FAILS:", fails if fails else "none")
    return not fails


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox", "both"), default="both")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "spF"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-spf-input", env="set -o pipefail &&", shots_to=shots))
    res = [check(b, args.testn) for b in (("chromium", "firefox") if args.browser == "both" else (args.browser,))]
    print("PASS" if all(res) else "FAIL")
    sys.exit(0 if all(res) else 1)
