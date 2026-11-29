#!/usr/bin/env python3
"""Real-input check for cards #66 (files open in a new tab) and #67 (+ New menu order and icons).
Written, not yet run: the verify helper runs it.

    python3 testing/new-tab-input.py --testn N [--browser chromium|firefox] [--shots DIR]

Coded: only (1) + the menu screenshots. TO DO by the verify helper: (2) and (3) below.
Checks: (1) the New menu rows exist in this order top to bottom: Upload file, Upload folder, New folder,
New spreadsheet, New document, (New presentation), New Kanban board, New notebook, From a template...
(2) a Kanban board opened by double-click AND by Enter opens a NEW tab (context.pages grows) with
?board=<id>, the Drive tab stays; (3) a .txt opens in Drive's preview, no new tab.
Screenshots of the open menu (light + dark) go to --shots. Run via starbase_ui.ship_and_run like new-button-input.py.
"""
import sys, time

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
            s.open("drive")
            s.click_text("New")
            s.wait_for(lambda: s.snapshot("home.new.menu_open") is True, secs=10)
            time.sleep(1.5)
            t = s.snapshot().get("targets") or {}
            ys = [t[r][1] for r in ORDER if r in t]
            check(f"{theme}: menu rows in order", len(ys) == len(ORDER) and ys == sorted(ys), f"{len(ys)}/{len(ORDER)} rows")
            s.shot(f"new-menu-{theme}")
            if theme != "light":
                continue
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    remote(sys.argv)
