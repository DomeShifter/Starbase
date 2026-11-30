#!/usr/bin/env python3
"""Real-input check of the Kanban archive list (card 103): shared rows and buttons, restore, delete, empty state.

Archive two cards, open Archive, restore one, delete the other (via the confirm dialog), see "No archived cards".
Run on CT105 against a test server: python3 -I testing/kanban_archive_list_input.py --testn 20 [--browser chromium|firefox]
"""

import argparse
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        name = f"Archive {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
        api = root + "/" + row["id"]

        def board():
            return s.pg.request.get(api).json()

        for title in ("First", "Second"):
            s.click_text("kanban:add:0")
            s.click_text("kanban:card-title")
            s.pg.keyboard.type(title)
            s.click_text("kanban:apply-card")
            assert s.wait_text("kanban:save:saved")
        for _ in range(2):
            s.click_text("kanban:expand:0:0")
            s.click_text("kanban:archive-card")
            assert s.wait_text("kanban:save:saved")
        assert s.wait_for(lambda: len(board()["archive"]) == 2)

        s.click_text("kanban:archive")
        # Shared rows: one per card, each with its own Restore / Delete forever.
        for i in (0, 1):
            assert s.wait_text(f"kanban:archived:{i}")
            assert s.wait_text(f"kanban:restore:{i}")
            assert s.wait_text(f"kanban:delete:{i}")
        s.shot(f"{browser}-archive-list")
        # Restore the first: it goes back to the first column.
        s.click_text("kanban:restore:0")
        assert s.wait_for(lambda: len(board()["archive"]) == 1 and len(board()["columns"][0]["cards"]) == 1)
        # Delete the other: confirm dialog, then gone.
        s.click_text("kanban:delete:0")
        assert s.wait_text("kanban_delete:ok")
        s.click_text("kanban_delete:ok")
        assert s.wait_for(lambda: board()["archive"] == [])
        assert s.wait_text("kanban:archive-empty")
        print("kanban archive list ok", browser)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-archive-list-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/ka103")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
