#!/usr/bin/env python3
# Last updated: 2026-12-10T07:00:00Z
"""Card 310 slice 5: the folder icon (bar:place) in Docs and Slides opens the shared Move flow. Real input.
Per app: make a folder C310S5 <app> <browser> <time> (API, as ada); open a new file (?new=1); smoke: click into the
main content, type (Docs) or add a slide (Slides), wheel-scroll, each asserted; wait for the first save (the place
shows); click the folder icon, click the new folder row, Move here: the file is in that folder (API), the hover text
names it, the toast shows; click Undo: the file is back at the top.
Run: starbase-browser-kit run JOB testing/card310_s5_docs_slides_move_input.py [firefox]"""
import os
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U  # noqa: E402,F401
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
        snap = lambda k: s.snapshot(k)  # noqa: E731
        place = lambda: snap("place") or {}  # noqa: E731
        tg = lambda: snap("targets") or {}  # noqa: E731

        for app in ("docs", "slides"):
            dest_name = f"C310S5 {app} {browser} {int(time.time())}"
            dest = api("post", f"api/folders?name={quote(dest_name)}").json()["path"]
            s.open(app, path=f"/{app}/?new=1&test")
            time.sleep(3)
            # Smoke: click into the main content, type / edit, wheel.
            s.click_xy(640, 420)
            if app == "docs":
                s.pg.keyboard.type(f"hello {browser}", delay=40)
                ok("smoke: docs typing lands in the text", s.wait_for(lambda: f"hello {browser}" in (snap("text") or ""), secs=8), snap("text"))
            else:
                n0 = snap("slides") or 0
                s.hook("slide.new")
                ok("smoke: slides gets a new slide", s.wait_for(lambda: (snap("slides") or 0) > n0, secs=8), (n0, snap("slides")))
            s.pg.mouse.wheel(0, 400)
            time.sleep(0.5)
            s.pg.mouse.wheel(0, -400)
            ok(f"{app}: the folder icon appears with the place", s.wait_for(lambda: place().get("place") and "bar:place" in tg(), secs=40), place())
            fid = place().get("id")
            folder_of = lambda: next((f["folder"] for f in api("get", "api/files").json()["files"] if f["id"] == fid), None)  # noqa: E731
            top = folder_of()
            s.shot(f"{browser}-{app}-sbs-1280-rest")
            s.click_text("bar:place")
            ok(f"{app}: the picker opens", s.wait_for(lambda: place().get("open"), secs=15), place())
            ok(f"{app}: Move here turns on once saved", s.wait_for(lambda: place().get("saving") is False, secs=15), place())
            s.shot(f"{browser}-{app}-sbs-1280-move")
            ok(f"{app}: the new folder is listed", s.wait_for(lambda: f"{app}:move:row:{dest_name}" in tg(), secs=10), [k for k in tg() if "move" in k][:12])
            s.click_text(f"{app}:move:row:{dest_name}")
            s.click_text(f"{app}:move:main")
            ok(f"{app}: moved into the folder", s.wait_for(lambda: folder_of() == dest, secs=15), (folder_of(), dest))
            ok(f"{app}: the hover text names it", s.wait_for(lambda: dest_name in (place().get("place") or ""), secs=15), place())
            ok(f"{app}: the toast has Undo", s.wait_for(lambda: "snackbar:action" in tg(), secs=8), list(tg())[:20])
            s.shot(f"{browser}-{app}-sbs-1280-toast")
            s.click_text("snackbar:action")
            ok(f"{app}: Undo puts it back", s.wait_for(lambda: folder_of() == top, secs=15), (folder_of(), top))
            ok(f"{app}: the hover text is back", s.wait_for(lambda: dest_name not in (place().get("place") or ""), secs=15), place())
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
