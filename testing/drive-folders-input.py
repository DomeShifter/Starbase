#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 140: Drive's left list = exactly the Drive folders of Settings > Folders (Chromium + Firefox).
Run:  python3 testing/drive-folders-input.py --testn N   (STARBASE_THEME=dark for the dark run; Drive dialogs follow Settings)
Test server: owner ada with 15 mounted folders ada/starbase-mounts/{Work,Study,...,Other Files} (bind mounts +
.starsheets/mounts.json, as testing/folder-picker-many-places-input.py), ada's Drive list = My files only.
Checks at 1280x720: no EXTRA FOLDERS section and no mounted folder in the left list; Settings > Drive folders > Add a
folder > Place "Other Files" > Add shows 'Other Files' in Drive's left list at once (no reload); opening it lists its
files; Remove in Settings takes it out of Drive at once; a Photos folder added from Settings does not appear in Drive
and Photos' settings Add folder opens its picker; smoke: click into the list, type in search, wheel-scroll."""
import argparse, os, sys, time
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

P = "settings:folders:drive"
OTHER = "ada/starbase-mounts/Other Files"
FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'}, body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser, testn):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    with Session(browser, testn=testn) as s:
        s.sign_in("ada"); s.open("drive")
        s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(1.5)
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        extra = lambda: (s.snapshot().get("home") or {}).get("extra_folders")  # noqa: E731
        lst = lambda k: call("GET", "api/library-paths", None)[1][k]  # noqa: E731
        for k in ("drive", "photos"):  # start clean: only the first entry of each list
            for e in lst(k)[1:]:
                call("DELETE", f"api/library-paths/{k}/{e['id']}", None)
        s.pg.reload(); s.open("drive"); time.sleep(2)
        t = tg()
        ok("start: 15 mounted folders, none listed in Drive", extra() == [] and not [k for k in t if k.startswith("drive:extra")], (extra(), [k for k in t if k.startswith("drive:")]))
        s.shot(f"{browser}-1-before")
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("appearance:now"), secs=8), "Settings did not open"
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg().get(f"{P}:add"), secs=8), "no Add"
        s.click_text(f"{P}:add")
        assert s.wait_for(lambda: tg().get(f"{P}:use") and not ((s.snapshot("account.folders") or {}).get("editor") or {}).get("loading"), secs=10)
        s.click_text(f"select:{P}:place")
        assert s.wait_for(lambda: tg().get(f"select:{P}:place:Work"), secs=6), "menu rows missing"
        for _ in range(4):
            if tg().get(f"select:{P}:place:Other Files"):
                break
            s.pg.mouse.move(570, 300); s.pg.mouse.wheel(0, 300); time.sleep(0.6)
        s.click_text(f"select:{P}:place:Other Files")
        s.wait_for(lambda: ((s.snapshot("account.folders") or {}).get("editor") or {}).get("place") not in (None, "my"), secs=6)
        s.click_text(f"{P}:use")
        ok("Add saved Other Files", s.wait_for(lambda: OTHER in [e["path"] for e in lst("drive")], secs=8), lst("drive"))
        s.key("Escape"); time.sleep(0.6)
        ok("Drive shows it at once (no reload)", s.wait_for(lambda: extra() == [OTHER] and tg().get("drive:extra:Other Files"), secs=8), (extra(), [k for k in tg() if k.startswith("drive:")]))
        ok("no EXTRA FOLDERS heading", "drive:extra_folders" not in tg())
        ok("only it, none of the 14 other mounted folders", len([k for k in tg() if k.startswith("drive:extra:")]) == 1)
        s.shot(f"{browser}-2-added")
        s.click_text("drive:extra:Other Files")
        files = lambda: [f["name"] for f in ((s.snapshot().get("home") or {}).get("files") or [])]  # noqa: E731
        ok("opening it lists note.txt", s.wait_for(lambda: "note.txt" in files(), secs=8), files())
        s.shot(f"{browser}-3-opened")
        # smoke: click into the content, type in search, wheel-scroll
        s.click_text("drive:search"); s.pg.keyboard.type("note", delay=30); time.sleep(1.2)
        ok("smoke: typing in search filters", files() == ["note.txt"], files())
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(0.8)
        s.click_text("drive:extra:Other Files")  # back to the folder after search; also a click into the sidebar
        s.pg.set_viewport_size({"width": 1280, "height": 300}); time.sleep(1)
        s.click_text("Starbase Drive"); time.sleep(1.5)
        fl = lambda: (s.snapshot().get("home") or {}).get("files") or []  # noqa: E731
        if fl():
            y0 = fl()[0]["rect"][1]; s.pg.mouse.move(700, 200); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
            ok("smoke: wheel scrolls main content (or list fits)", fl()[0]["rect"][1] != y0 or len(fl()) < 5, y0)
        else:
            ok("smoke: My files shows items", False, "empty")
        s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(1)
        # Photos folders: adding one must not add a Drive entry
        entry = call("POST", "api/library-paths/photos", {"path": OTHER})
        time.sleep(1)
        # Remove in Settings
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("appearance:now"), secs=8)
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg().get(f"{P}:remove:{OTHER}"), secs=8), [k for k in tg() if "settings:folders" in k]
        s.click_text(f"{P}:remove:{OTHER}")
        assert s.wait_for(lambda: tg().get(f"{P}:remove-ok:{OTHER}"), secs=6), "no in-row Remove confirm"
        s.click_text(f"{P}:remove-ok:{OTHER}")
        ok("Remove took it out of the Drive list", s.wait_for(lambda: OTHER not in [e["path"] for e in lst("drive")], secs=8))
        s.key("Escape"); time.sleep(0.6)
        ok("gone from Drive at once (no reload)", s.wait_for(lambda: extra() == [] and not tg().get("drive:extra:Other Files"), secs=8), extra())
        s.shot(f"{browser}-4-removed")
        # Photos settings Add folder opens its picker (left over from card 138)
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("appearance:now"), secs=8)
        if os.environ.get("STARBASE_THEME") == "dark":  # Drive dialogs follow Settings > Appearance > Dark
            if not (s.snapshot("account") or {}).get("dark"):
                s.click_text("appearance:now"); time.sleep(0.8)
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: tg().get("settings:folders:photos:add"), secs=8)
        s.pg.mouse.move(640, 400); s.pg.mouse.wheel(0, 3000); time.sleep(0.8)  # the dialog scrolls: Photos' Add is below the fold
        s.click_text("settings:folders:photos:add")
        ok("Photos Add folder opens the picker", s.wait_for(lambda: tg().get("settings:folders:photos:use"), secs=10), [k for k in tg() if "photos" in k])
        s.shot(f"{browser}-5-photos-add")
        s.key("Escape"); time.sleep(0.5)
        for e in lst("photos")[1:]:
            call("DELETE", f"api/library-paths/photos/{e['id']}", None)
    return not fails


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "df140"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-df140", env="set -o pipefail &&", shots_to=shots))
    res = [check(b, a.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)
