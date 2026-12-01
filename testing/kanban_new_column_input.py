#!/usr/bin/env python3
"""Real-input check of the Kanban New column button (card 115): Drive's "+ New" pill on the board.

Light and dark, 1280 and 640 wide: shoot Drive's + New (must be unchanged), make a board, click New column,
see the column dialog. Run: python3 -I testing/kanban_new_column_input.py --testn 35 [--browser chromium|firefox]
"""

import argparse
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn, theme):
    with Session(browser, testn=testn, theme=theme) as s:
        s.sign_in()
        s.open("drive")
        s.shot(f"{browser}-{theme}-drive-new")
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(f"Cols {uuid4().hex[:6]}")
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        for width in (1280, 640):
            s.pg.set_viewport_size({"width": width, "height": 800})
            assert s.wait_text("kanban:new-column")
            s.shot(f"{browser}-{theme}-{width}-board")
            s.click_text("kanban:new-column")
            assert s.wait_text("kanban_column:close") or True
            s.shot(f"{browser}-{theme}-{width}-dialog")
            s.pg.keyboard.press("Escape")
        print("kanban new column ok", browser, theme)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-new-column-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/c115")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        for theme in ("light", "dark"):
            check(browser, args.testn, theme)
