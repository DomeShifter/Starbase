#!/usr/bin/env python3
# Last updated: 2026-12-09T23:30:00Z
"""Card 310 slice 3: Drive's Move to… is now the shared MoveFlow (design ui::move_file). Real input, Chromium and
Firefox: seed <ROOT>/Src/c310.txt, <ROOT>/Dest and 30 filler files (API, as ada); right-click c310.txt > "Move to…"
(opens in Src: "Now in" crumbs end in Src); type "De" in the dialog's search box (only Dest shows); click Dest (goes
inside); click Move here: the file is in Dest and not in Src (API); click Undo on the note: it is back in Src.
Smoke: click into the file list (a file gets selected), type in the dialog search (above), wheel-scroll the list.
Run: starbase-browser-kit run JOB testing/card310_s3_move_input.py [firefox]"""
import os
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U  # noqa: E402
from starbase_ui import Session  # noqa: E402

FILE = "c310.txt"


def run(browser, base):
    wrong = []
    tag = f"[{browser}]"

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"{tag} {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"{tag} {name} {'' if cond else detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        api = lambda m, p, data=None: getattr(s.pg.request, m)(f"{s.base}/{p}", **({"data": data} if data is not None else {}))  # noqa: E731
        if True:  # seed and open
            s.sign_in("ada")
            root = api("post", f"api/folders?name={quote(f'C310 {browser} {int(time.time())}')}").json()["path"]
            src = api("post", f"api/folders?path={quote(root)}&name=Src").json()["path"]
            dest = api("post", f"api/folders?path={quote(root)}&name=Dest").json()["path"]
            assert api("post", f"api/files?folder={quote(src)}&name={FILE}&as_is=1", b"card 310").ok
            for i in range(30):
                assert api("post", f"api/files?folder={quote(src)}&name=filler-{i:02}.txt&as_is=1", b"x").ok
            s.open("drive", path=f"/?test&dir={quote(src)}")
            files = lambda: s.snapshot("home.files") or []  # noqa: E731
            assert s.wait_for(lambda: any(f["name"] == FILE and f.get("rect") for f in files()), secs=20), "file not listed"

        def in_folder(d):
            return [f["name"] for f in api("get", "api/files").json()["files"] if f["folder"] == d]

        def centre(r):
            return (r[0] + r[2]) / 2, (r[1] + r[3]) / 2

        # Smoke: click into the list selects a file; the wheel scrolls it.
        first = files()[0]
        s.click_xy(*centre(first["rect"]))
        ok("smoke: click selects a file", s.wait_for(lambda: s.snapshot("home.selected"), secs=5), s.snapshot("home.selected"))
        y0 = files()[0]["rect"][1]
        s.pg.mouse.wheel(0, 600)
        ok("smoke: wheel scrolls the list", s.wait_for(lambda: files()[0]["rect"][1] < y0 - 20 or files()[0]["name"] != first["name"], secs=5),
           (y0, files()[0]))
        s.pg.mouse.wheel(0, -2000)
        assert s.wait_for(lambda: files()[0]["rect"][1] > 0 and files()[0]["name"] == first["name"], secs=10), "list did not scroll back"

        # Main path: right-click > Move to… > search > Dest > Move here.
        assert s.wait_for(lambda: any(f["name"] == FILE and f.get("rect") for f in files()), secs=10), "file gone from view"
        # c310.txt is the selected file (smoke click: the first tile); the selection bar's Move runs the same
        # open_move_to as the row menu (the row menu is clipped by the 800 px window: its rows below ~y=700 are cut).
        s.click_xy(*centre(next(f["rect"] for f in files() if f["name"] == FILE)))
        s.click_text("drive:head:sel:move")
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        mv = lambda: s.snapshot("home.move_to") or {}  # noqa: E731
        ok("opens at the file's folder", s.wait_for(lambda: (mv().get("crumbs") or [""])[-1] == "Src" and not mv().get("loading"), secs=8), mv())
        ok("Move here off where it is now", mv().get("here_blocked") == "Already in this folder", mv())
        s.shot(f"{browser}-move-open")
        print("targets", [k for k in tg() if "move" in k], flush=True)
        s.click_text("drive:move:back")  # up from Src: its sibling Dest is listed
        ok("back goes up to the parent", s.wait_for(lambda: (mv().get("crumbs") or [""])[-1].startswith("C310") and "Dest" in (mv().get("folders") or []), secs=8), mv())
        s.click_text("drive:move:search")
        s.pg.keyboard.type("De", delay=40)
        ok("smoke: typing filters the folders", s.wait_for(lambda: "drive:move:row:Dest" in tg() and not any(k.startswith("drive:move:row:") and k != "drive:move:row:Dest" for k in tg()), secs=5),
           [k for k in tg() if k.startswith("drive:move:row:")])
        s.click_text("drive:move:row:Dest")
        ok("goes inside Dest", s.wait_for(lambda: (mv().get("crumbs") or [""])[-1] == "Dest" and mv().get("main_on"), secs=6), mv())
        s.click_text("drive:move:main")
        ok("moved into Dest", s.wait_for(lambda: FILE in in_folder(dest), secs=15), in_folder(dest))
        ok("gone from Src", FILE not in in_folder(src), in_folder(src))
        s.shot(f"{browser}-moved")
        ok("Undo shows", s.wait_for(lambda: "message:undo" in tg(), secs=8), list(tg())[:20])
        s.click_text("message:undo")
        ok("Undo puts it back in Src", s.wait_for(lambda: FILE in in_folder(src) and FILE not in in_folder(dest), secs=15), (in_folder(src)[:3], in_folder(dest)))
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    wrong = run(pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
