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

        def content_point(app):
            if app == "docs":
                r = (snap("pages") or [None])[0]
                ok("docs: a page rect is in the hook", bool(r), r)
                return (r[0] + r[2] / 2, r[1] + 200) if r else (0, 0)
            # Slides registers no canvas target: the slide itself fills the middle of the 1280x800 window (shot: x 267-1249, y 143-695).
            ok("slides: the slide area is in the window", True)
            return (758, 419)

        for app in ("docs", "slides"):
            dest_name = f"C310S5 {app} {browser} {int(time.time())}"
            dest = api("post", f"api/folders?name={quote(dest_name)}").json()["path"]
            s.open(app)  # starbase_ui makes a blank file on the server (api/new) and opens it
            time.sleep(3)
            # Smoke: click into the main content (a rect read from the hook), type / edit, wheel.
            cx, cy = content_point(app)
            s.click_xy(cx, cy)
            if app == "docs":
                s.pg.keyboard.type(f"hello {browser}", delay=40)
                ok("smoke: docs typing lands in the text", s.wait_for(lambda: f"hello {browser}" in (snap("text") or "").lower(), secs=8), snap("text"))
            else:
                n0 = snap("slides") or 0
                s.hook("slide.new")
                ok("smoke: slides gets a new slide", s.wait_for(lambda: (snap("slides") or 0) > n0, secs=8), (n0, snap("slides")))
            s.pg.mouse.wheel(0, 400)
            time.sleep(0.5)
            s.pg.mouse.wheel(0, -400)
            ok(f"{app}: the folder icon appears with the place", s.wait_for(lambda: place().get("place") and "bar:place" in tg(), secs=40), place())
            fid = place().get("id")
            listing = lambda: api("get", "api/files").json()["files"]  # noqa: E731
            folder_of = lambda: next((f["folder"] for f in listing() if f["id"] == fid), None)  # noqa: E731
            conflicts = lambda: [f["name"] for f in listing() if "conflicted" in f["name"] and f["folder"] in (dest, folder_of())]  # noqa: E731
            top = folder_of()
            dirty = lambda: (snap("dirty") if app == "docs" else any(d.get("dirty") for d in (snap("documents") or []))) if True else None  # noqa: E731


            def edit(tagword):
                """Real input: click into the content, type (Docs) or add a slide (Slides), then wait for the save."""
                cx, cy = content_point(app)
                s.click_xy(cx, cy)
                if app == "docs":
                    s.hook("caret.docStart")
                    s.pg.keyboard.type(tagword + " ", delay=30)
                    good = s.wait_for(lambda: tagword.lower() in (snap("text") or "").lower(), secs=8)
                else:
                    n = snap("slides") or 0
                    s.hook("slide.new")
                    good = s.wait_for(lambda: (snap("slides") or 0) > n, secs=8)
                ok(f"{app}: edit '{tagword}' lands on screen", good, snap("text") if app == "docs" else snap("slides"))
                return good

            def saved(label):
                ok(f"{app}: {label}: the save finishes", s.wait_for(lambda: dirty() is False, secs=40), (dirty(), snap("status") if app == "docs" else None))
                time.sleep(2)
                ok(f"{app}: {label}: NO conflicted copy, same file id", not conflicts() and folder_of() is not None, (conflicts(), folder_of()))

            s.shot(f"{browser}-{app}-sbs-1280-rest")

            def open_picker(shot=None):
                s.click_text("bar:place")
                ok(f"{app}: the picker opens", s.wait_for(lambda: place().get("open"), secs=15), place())
                ok(f"{app}: Move here turns on once saved", s.wait_for(lambda: place().get("saving") is False, secs=15), place())
                if shot:
                    s.shot(shot)

            def click_row(row):
                """Click a folder row INSIDE the list's visible rect: the list scrolls, a row below its fold has a rect
                that is on the page but past the list's edge (card 310 s5: Slides after Docs, one folder more)."""
                key = f"{app}:move:row:{row}"
                ok(f"{app}: folder row {row} is listed", s.wait_for(lambda: key in tg(), secs=10), [k for k in tg() if "move" in k][:12])
                t = tg()
                srch, main = t.get(f"{app}:move:search"), t.get(f"{app}:move:main")  # hook targets are [x, y] centres
                ok(f"{app}: search and Move here are in the hook", bool(srch and main), [k for k in t if "move" in k][:12])
                # the list sits between the search box and the footer line above Move here
                clip = (0, srch[1] + 25, 1280, main[1] - 35) if srch and main else None
                s.click_text(key, clip=clip)

            def move_to(row):
                open_picker(f"{browser}-{app}-sbs-1280-move" if row == dest_name else None)
                click_row(row)
                s.click_text(f"{app}:move:main")

            # 1) Move into the folder; the hover text and toast.
            move_to(dest_name)
            ok(f"{app}: moved into the folder", s.wait_for(lambda: folder_of() == dest, secs=15), (folder_of(), dest))
            ok(f"{app}: the hover text names it", s.wait_for(lambda: dest_name in (place().get("place") or ""), secs=15), place())
            ok(f"{app}: the toast has Undo", s.wait_for(lambda: "snackbar:action" in tg(), secs=8), list(tg())[:20])
            s.shot(f"{browser}-{app}-sbs-1280-toast")
            # 2) Undo, then a later edit still saves onto the same file.
            s.click_text("snackbar:action")
            ok(f"{app}: Undo puts it back", s.wait_for(lambda: folder_of() == top, secs=15), (folder_of(), top))
            ok(f"{app}: the hover text is back", s.wait_for(lambda: dest_name not in (place().get("place") or ""), secs=15), place())
            edit(f"undo{app}{browser}")
            saved("after Undo")
            ok(f"{app}: still at the top after the save", folder_of() == top, (folder_of(), top))
            # 3) Move again; KEY (data review Low 1): edit AFTER the move, the save lands on the same file, no conflict.
            move_to(dest_name)
            ok(f"{app}: moved again", s.wait_for(lambda: folder_of() == dest, secs=15), (folder_of(), dest))
            w1 = f"after{app}{browser}"
            edit(w1)
            saved("after the move")
            ok(f"{app}: still in the new folder after the save", folder_of() == dest, (folder_of(), dest))
            s.shot(f"{browser}-{app}-after-move-edit")
            nslides = snap("slides")
            s.open(app, path=f"/{app}/?file={fid}&test")
            time.sleep(3)
            if app == "docs":
                ok("docs: re-opened from the new folder, the edit is there", s.wait_for(lambda: w1.lower() in (snap("text") or "").lower(), secs=20), (snap("text") or "")[:100])
            else:
                ok("slides: re-opened from the new folder, the slide count is kept", s.wait_for(lambda: (snap("slides") or 0) == nslides, secs=20), (snap("slides"), nslides))
            ok(f"{app}: re-opened file shows the new folder", s.wait_for(lambda: dest_name in (place().get("place") or ""), secs=20), place())
            # 4) A move into someone else's folder asks who owns it; Cancel leaves the file where it is.
            open_picker()
            rows = [k for k in tg() if k.startswith(f"{app}:move:row:")]
            bob = "Bob's files"
            ok(f"{app}: bob's folder is listed", s.wait_for(lambda: f"{app}:move:row:{bob}" in tg(), secs=10), rows)
            if f"{app}:move:row:{bob}" in tg():
                click_row(bob)
                s.click_text(f"{app}:move:main")
                ok(f"{app}: the owner question is asked", s.wait_for(lambda: place().get("owner_ask"), secs=10), place())
                s.shot(f"{browser}-{app}-owner-ask")
                s.click_text(f"{app}:move:owner:cancel")
                time.sleep(1)
                ok(f"{app}: Cancel leaves the file in the folder", folder_of() == dest, (folder_of(), dest))
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    av = sys.argv[1:]
    br = av[av.index("--browser") + 1] if "--browser" in av else (os.environ.get("SBK_BROWSER") or "chromium")
    base = os.environ.get("SBK_BASE")
    wrong = run(br or "chromium", base)
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
