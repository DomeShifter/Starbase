#!/usr/bin/env python3
"""Real-input check for cards #66 (boards and notebooks open in a new tab) and #67 (+ New menu order, icons, Upload folder).

    python3 testing/new-tab-input.py --testn N [--browser chromium|firefox] [--shots DIR]

Checks, light and dark:
(1) the New menu rows are in this order top to bottom: Upload file, Upload folder, New folder, New spreadsheet,
    New document, New Kanban board, New notebook, From a template... (screenshot of the open menu per theme);
(2) a Kanban board and a notebook, opened by double-click AND by Enter, open a NEW tab (?board= / ?notes=) while the Drive tab
    stays on Drive; (3) a .txt still opens in Drive's own preview, no new tab;
(4) Upload folder (real click on the row, folder picker answered with a folder holding a sub-folder): the same tree is in Drive.
"""
import os, sys, tempfile, time
from uuid import uuid4

ORDER = ["Upload file", "Upload folder", "New folder", "New spreadsheet", "New document", "New Kanban board", "New notebook", "From a template…"]


def remote(argv):
    from starbase_ui import Session
    br = argv[argv.index("--browser") + 1] if "--browser" in argv else "chromium"
    testn = int(argv[argv.index("--testn") + 1])
    fails = []

    def check(what, ok, detail=""):
        print(br, "PASS" if ok else "FAIL", what, detail, flush=True)
        if not ok:
            fails.append(what)

    for theme in ("light", "dark"):
        with Session(browser=br, testn=testn, theme=theme) as s:
            s.sign_in()
            tag = uuid4().hex[:6]
            files = lambda: s.pg.request.get(s.base + "/api/files").json()["files"]
            s.open("drive")
            s.click_text("New")
            s.wait_for(lambda: s.snapshot("home.new.menu_open") is True, secs=10)
            time.sleep(1.5)
            t = s.snapshot().get("targets") or {}
            ys = [t[r][1] for r in ORDER if r in t]
            check(f"{theme}: menu rows in order", len(ys) == len(ORDER) and ys == sorted(ys), f"{len(ys)}/{len(ORDER)} rows")
            s.shot(f"new-menu-{theme}")
            s.key("Escape")

            # make a board, a notebook and a text file (UI for the first two, as a person does)
            board, nb = f"NT Board {tag}", f"NT Notes {tag}"
            s.click_text("New"); s.click_text("New Kanban board")
            s.click_text("kanban:board-name"); s.pg.keyboard.type(board); s.click_text("kanban:create")
            check(f"{theme}: board created", s.wait_text("kanban:save:saved"))
            s.open("drive")
            s.click_text("New"); s.click_text("New notebook")
            s.click_text("notes:notebook-name"); s.pg.keyboard.type(nb); s.click_text("notes:create")
            check(f"{theme}: notebook created", s.wait_for(lambda: (s.snapshot("home.notes") or {}).get("name") == nb + ".notes"))
            txt = f"nt-{tag}.txt"
            s.pg.request.post(s.base + f"/api/files?name={txt}&as_is=1", data=b"hello preview")
            s.open("drive")

            def new_tab_check(label, name, param, how):
                s.wait_text(f"item:{name}")
                s.click_text(f"item:{name}")
                before = len(s.pg.context.pages)
                drive = s.pg
                if how == "double-click":
                    s.double_click_text(f"item:{name}")
                else:
                    s.key("Return")
                grew = False
                for _ in range(100):  # pump Playwright's event loop: the new page is only listed once it has processed events
                    if len(s.pg.context.pages) == before + 1:
                        grew = True; break
                    drive.wait_for_timeout(100)
                pages = s.pg.context.pages
                new = pages[-1] if grew else None
                url = new.url if new else ""
                if not grew:
                    print(br, "debug pages:", [pg.url[-40:] for pg in s.pg.context.pages], "drive:", drive.url[-40:], flush=True)
                check(f"{theme}: {label} {how} opens a new tab", grew and f"{param}=" in url, url[-60:])
                check(f"{theme}: {label} {how} old tab stays on Drive", f"{param}=" not in drive.url and (s.snapshot("home.kanban") or {}).get("open") is not True, drive.url[-40:])
                if new:
                    time.sleep(2)
                    new.close()
                    for _ in range(50):
                        if len(s.pg.context.pages) == before: break
                        drive.wait_for_timeout(100)
                s.pg = drive
                drive.bring_to_front()
                time.sleep(1)

            for label, name, param in (("board", board + ".kanban", "board"), ("notebook", nb + ".notes", "notes")):
                for how in ("double-click", "Enter"):
                    new_tab_check(label, name, param, how)

            # (3) preview stays in Drive
            before = len(s.pg.context.pages)
            s.wait_text(f"item:{txt}")
            for _ in range(8):  # the new file sorts below the fold on a busy test server: scroll it into view first
                y = (s.snapshot().get("targets") or {}).get(f"item:{txt}", [0, 0])[1]
                if 120 < y < 700: break
                s.pg.mouse.move(700, 400); s.pg.mouse.wheel(0, 350); time.sleep(0.6)
            s.click_text(f"item:{txt}")
            s.double_click_text(f"item:{txt}")
            ok = s.wait_for(lambda: s.snapshot("home.preview.content") not in (None, "loading"), secs=15)
            check(f"{theme}: .txt opens in Drive's preview, no new tab", ok and len(s.pg.context.pages) == before, str(s.snapshot("home.preview.content")))
            s.shot(f"preview-{theme}")
            s.key("Escape")

            # (4) Upload folder
            root = tempfile.mkdtemp()
            top = os.path.join(root, f"Tree {tag}")
            os.makedirs(os.path.join(top, "sub", "deep"))
            for rel, body in (("a.txt", "a"), ("sub/b.txt", "b"), ("sub/deep/c.txt", "c")):
                open(os.path.join(top, rel), "w").write(body)
            s.open("drive")
            s.click_text("New")
            s.wait_for(lambda: s.snapshot("home.new.menu_open") is True, secs=10); time.sleep(1.5)
            got = []; h = lambda c: got.append(c)
            s.pg.on("filechooser", h)
            s.click_text("Upload folder")
            t0 = time.time()
            while not got and time.time() - t0 < 8: s.pg.wait_for_timeout(100)
            s.pg.remove_listener("filechooser", h)
            check(f"{theme}: Upload folder opens a folder picker", bool(got))
            if got:
                got[0].set_files(top)
                tree = lambda: sorted(f["name"] for f in files() if f["name"] in ("a.txt", "b.txt", "c.txt") and f"Tree {tag}" in str(f.get("path") or f.get("folder")))
                def where():
                    out = {}
                    for f in files():
                        if f["name"] in ("a.txt", "b.txt", "c.txt") and f"Tree {tag}" in str(f.get("path") or f.get("folder")):
                            out[f["name"]] = f.get("path") or f.get("folder")
                    return out
                s.wait_for(lambda: len(tree()) >= 3, secs=30)
                w = where()
                check(f"{theme}: folder tree arrived", len(w) == 3 and all(f"Tree {tag}" in str(p) for p in w.values()), str(w))
                fol = [f for f in files() if f.get("is_dir") or f.get("kind") == "folder"]
                print(br, "info folders:", [f.get("path") or f.get("name") for f in files() if "Tree" in str(f.get("path", "")) + str(f.get("name"))][:8], flush=True)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        remote(sys.argv)
    sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
    import starbase_ui
    a = sys.argv[1:]
    shots = None
    if "--shots" in a:
        i = a.index("--shots"); shots = a[i + 1]; a = a[:i] + a[i + 2:]
    sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/new-tab-input", pyname="p.py", shots_to=shots))
