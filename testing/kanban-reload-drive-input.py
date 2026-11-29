#!/usr/bin/env python3
"""Card 57: a board opened by clicking it in Drive keeps ?board= so the browser's reload, Back and Forward work."""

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
        name = f"Reload {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        row = next(r for r in s.pg.request.get(s.base + "/api/files").json()["files"] if r["name"] == name + ".kanban")
        kb = lambda: s.snapshot("home.kanban") or {}
        opened = lambda: kb().get("open") and kb().get("id") == row["id"]

        # James's exact path: hard reload Drive, click the board in the file list, reload.
        s.pg.goto(s.base + "/?test")
        s.pg.reload()
        assert s.wait_text(f"item:{name}.kanban"), "board not listed in Drive"
        assert not kb().get("open") and not kb().get("urlBoard")
        s.click_text(f"item:{name}.kanban")
        if not s.wait_for(opened, secs=4):  # some builds need a second click to open
            s.click_text(f"item:{name}.kanban")
        assert s.wait_for(opened), "board did not open from Drive"
        assert kb().get("urlBoard") == row["id"] and "board=" + row["id"] in s.pg.url, s.pg.url
        s.pg.reload()  # the browser's reload button
        assert s.wait_for(opened), "reload went back to Drive"
        s.pg.go_back()
        assert s.wait_for(lambda: not kb().get("open")), "Back should return to Drive"
        assert "board=" not in s.pg.url, s.pg.url
        s.pg.go_forward()
        assert s.wait_for(opened), "Forward should reopen the board"
        s.shot(f"kanban-reload-drive-{browser}")
        print(f"PASS {browser}: Drive click -> ?board=, reload keeps board, Back to Drive, Forward reopens", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-reload-drive-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k57")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
