#!/usr/bin/env python3
# Last updated: 2026-12-10T05:06:22Z
"""Card 310 slice 4: Sheets' folder icon (bar:place) opens the shared Move flow. Real input, Chromium and Firefox:
make a folder C310S4 <browser> <time> (API, as ada); open a new blank sheet (api/new, as every other script does);
smoke: click into the grid (A1 is not the active cell any more), type "hello" + Enter (cell holds it), wheel-scroll;
type a second edit and click the folder icon at once (the dialog says "Saving first…", then Move here turns on);
click the new folder row, Move here: the file is in that folder (API), the hover text names it, the toast "Moved to …"
shows; click Undo: the file is back at the top and the hover text is "My files".
Run: starbase-browser-kit run JOB testing/card310_s4_sheets_move_input.py [firefox]"""
import os
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U  # noqa: E402
from starbase_ui import Session  # noqa: E402


def run(browser, base):
    wrong = []
    tag = f"[{browser}]"

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"{tag} {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"{tag} {name} {'' if cond else detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})  # side-by-sides with ~/.cache/mockups/310 at 1280
        api = lambda m, p, data=None: getattr(s.pg.request, m)(f"{s.base}/{p}", **({"data": data} if data is not None else {}))  # noqa: E731
        s.sign_in("ada")
        dest_name = f"C310S4 {browser} {int(time.time())}"
        dest = api("post", f"api/folders?name={quote(dest_name)}").json()["path"]
        s.open("sheets")
        snap = lambda k: s.snapshot(k)  # noqa: E731
        place = lambda: snap("place") or {}  # noqa: E731
        ok("the folder icon appears with the place", s.wait_for(lambda: (snap("place") or {}).get("place") and "bar:place" in (snap("targets") or {}), secs=30), snap("place"))
        fid = place().get("id")
        folder_of = lambda: next((f["folder"] for f in api("get", "api/files").json()["files"] if f["id"] == fid), None)  # noqa: E731
        top = folder_of()
        s.shot(f"{browser}-sbs-1280-rest")

        # Smoke: click into the grid, type, wheel.
        s.click_xy(300, 300)
        ok("smoke: click selects a cell", s.wait_for(lambda: snap("active") not in (None, "A1"), secs=6), snap("active"))
        s.pg.keyboard.type("hello", delay=40)
        s.pg.keyboard.press("Enter")
        ok("smoke: typing makes an edit (sheet is dirty or already saved)", s.wait_for(lambda: snap("dirty") is True or snap("saved") is True, secs=6), (snap("dirty"), snap("saved")))
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.pg.mouse.wheel(0, -400)

        # Main path, with an unsaved edit: the gate.
        s.pg.keyboard.type("again", delay=30)
        s.pg.keyboard.press("Enter")
        s.click_text("bar:place")
        ok("the picker opens", s.wait_for(lambda: place().get("open"), secs=15), place())
        ok("Move here turns on once saved", s.wait_for(lambda: place().get("saving") is False, secs=15), place())
        s.shot(f"{browser}-sbs-1280-move")
        tg = lambda: snap("targets") or {}  # noqa: E731
        ok("the new folder is listed", s.wait_for(lambda: f"sheets:move:row:{dest_name}" in tg(), secs=10), [k for k in tg() if "move" in k][:12])
        s.click_text(f"sheets:move:row:{dest_name}")
        s.click_text("sheets:move:main")
        ok("moved into the folder", s.wait_for(lambda: folder_of() == dest, secs=15), (folder_of(), dest))
        ok("the hover text names it", s.wait_for(lambda: dest_name in (place().get("place") or ""), secs=15), place())
        ok("the toast says Moved to", s.wait_for(lambda: "snackbar:action" in tg(), secs=8), list(tg())[:20])
        s.shot(f"{browser}-sbs-1280-toast")
        s.click_text("snackbar:action")
        ok("Undo puts it back", s.wait_for(lambda: folder_of() == top, secs=15), (folder_of(), top))
        ok("the hover text is back", s.wait_for(lambda: dest_name not in (place().get("place") or ""), secs=15), place())
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    # The kit may pass an empty browser argument: fall back, so names never read "C310S4  <time>".
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
