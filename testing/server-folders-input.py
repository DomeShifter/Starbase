#!/usr/bin/env python3
"""Card 116 step 1 real input: Settings > Folders > Server folders (owner).

Needs a test server whose data folder has a real mount at ada/starbase-mounts/<folder>
(e.g. `mount --bind <some dir with photos> <data>/ada/starbase-mounts/Media` as root on the box,
before the server starts). Then, as ada (owner), Chromium and Firefox:
 1. Settings > Folders: the Server folders section lists <folder> "For ada, not added yet".
 2. Click "Add to ada": the row becomes "In ada's folders" with Remove; snackbar "Folder added.".
 3. Photos > Add folder: the picker offers the new place; add two folders inside it.
 4. Server folders > Remove: snackbar "Folder removed." with Undo; Undo gives it back.
State: snapshot account.folders -> server (list), notes, server_undo.
"""
import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


SUBS = ("Holiday", "Family")
PICS = 30  # jpgs in the two subfolders together


def reach(s, name, bottom=700):
    """Real wheel-scroll inside the Settings dialog until `name` is on screen: Server folders sits below the fold,
    and a click on its off-screen spot lands on the backdrop (no POST was sent; verify 2026-11-30)."""
    for _ in range(12):
        x, y = s._locate(name)
        if y < bottom:
            return
        subprocess.run(["xdotool", "mousemove", "640", "500", "click", "5"], check=True)
        time.sleep(0.4)
    raise AssertionError(f"{name} never scrolled into view (y={y})")


def check(browser, testn, folder):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        path = f"ada/starbase-mounts/{folder}"
        state = lambda: (s.snapshot("account.folders") or {})  # noqa: E731
        row = lambda: next((f for f in (state().get("server") or []) if f.get("path") == path), None)  # noqa: E731
        s.click_text("account:avatar")  # real clicks: the home screen has no `settings` hook
        s.click_text("Settings\u2026")
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: row() is not None, secs=15), f"{browser}: {path} not in Server folders (is it mounted?)"
        if row().get("given"):
            reach(s, f"settings:folders:server:row:{path}:remove")
            s.click_text(f"settings:folders:server:row:{path}:remove")
            assert s.wait_for(lambda: not row()["given"], secs=8), "remove (cleanup) failed"
        reach(s, f"settings:folders:server:row:{path}:add")
        s.click_text(f"settings:folders:server:row:{path}:add")
        assert s.wait_for(lambda: row()["given"], secs=8), f"Add did not give the folder: {state()}"
        s.shot(f"{browser}-given")
        dark = lambda: (s.click_text("tab:Appearance"), s.click_text("appearance:now"), time.sleep(1), s.click_text("tab:Folders"))  # noqa: E731
        dark(); reach(s, f"settings:folders:server:row:{path}:remove")
        s.shot(f"{browser}-given-dark"); dark()
        reach(s, f"settings:folders:server:row:{path}:remove")
        s.click_text(f"settings:folders:server:row:{path}:remove")
        assert s.wait_for(lambda: not row()["given"] and state().get("server_undo") == path, secs=8), "Remove/undo state"
        s.click_text("snackbar:action")
        assert s.wait_for(lambda: row()["given"], secs=8), "Undo did not give it back"
        # James's goal: Photos > Add folder, two subfolders of the new place, Photos shows both.
        s.pg.keyboard.press("Escape"); time.sleep(1)
        s.open("drive", tab="photos"); time.sleep(3)
        base = s.snapshot("home.photos.count") or 0
        s.click_text("account:avatar"); s.click_text("Settings\u2026"); s.click_text("tab:Folders")
        for sub in SUBS:
            reach(s, "settings:folders:photos:add"); s.click_text("settings:folders:photos:add")
            assert s.wait_for(lambda: (state().get("editor") or {}).get("places"), secs=8), "picker did not open"
            if state()["editor"].get("place_label") != folder:
                s.click_text("select:settings:folders:photos:place"); time.sleep(0.6)
                x, y = s._locate("select:settings:folders:photos:place"); s.click_xy(x, y + 40)  # 1st menu row = first mount (no hook target in menus)
                assert s.wait_for(lambda: state()["editor"].get("place_label") == folder, secs=6), ("place", state()["editor"])
            assert s.wait_for(lambda: s.snapshot("targets").get(f"settings:folders:photos:browse:{sub}"), secs=8), (f"picker: no {sub} in {folder}", state().get("editor"), s.shot(f"{browser}-picker"))
            s.click_text(f"settings:folders:photos:browse:{sub}")
            s.wait_for(lambda: (state().get("editor") or {}).get("selected") == sub, secs=6)
            s.click_text("settings:folders:photos:use")
            assert s.wait_for(lambda: any(r["path"].endswith(f"/{sub}") for r in state().get("photos", [])), secs=8), f"{sub} not listed"
        s.shot(f"{browser}-photos-folders")
        s.pg.keyboard.press("Escape"); time.sleep(1)
        s.open("drive", tab="photos"); time.sleep(3)
        if not s.snapshot("home.photos.count"):  # Photos opens on "This folder" (the account root): its empty state offers the real way in
            s.click_text("empty:Show all photos")
        assert s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= base + PICS, secs=120), ("Photos count", base, s.snapshot("home.photos.count"))
        s.shot(f"{browser}-photos")
        # smoke: click into the content, wheel-scroll, type in search
        s.pg.set_viewport_size({"width": 640, "height": 600}); time.sleep(1.5)
        y0 = s.pg.screenshot(); s.pg.mouse.move(400, 400); s.pg.mouse.click(400, 400); s.pg.keyboard.press("Escape")
        s.pg.mouse.wheel(0, 600); time.sleep(1)
        assert s.pg.screenshot() != y0, "smoke: wheel did not scroll Photos"
        s.shot(f"{browser}-photos-640")
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        s.open("drive"); time.sleep(4); s.hook("home:photos", on=False); time.sleep(2)
        assert s.wait_text("drive:search", secs=15), "no drive:search"; s.click_text("drive:search"); s.pg.keyboard.type("zzqq", delay=30); time.sleep(1.2)
        files = (s.snapshot().get("home") or {}).get("files") or []
        assert not files, f"smoke: typing in search did not filter: {len(files)}"
        # tidy: take the two Photos folders off again
        s.click_text("account:avatar"); s.click_text("Settings\u2026"); s.click_text("tab:Folders")
        for r in [r for r in state().get("photos", []) if r["path"].startswith(path)]:
            s.click_text(f"settings:folders:photos:remove:{r['path']}"); time.sleep(0.8)
            s.click_text(f"settings:folders:photos:remove-ok:{r['path']}"); time.sleep(1)
        print(f"{browser}: OK")
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--folder", default="Media")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "server-folders"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-server-folders", env="set -o pipefail &&", shots_to=shots))
    sys.exit(0 if all(check(b, args.testn, args.folder) for b in ("chromium", "firefox")) else 1)
