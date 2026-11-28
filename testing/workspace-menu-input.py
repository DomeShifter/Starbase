#!/usr/bin/env python3
"""Verify the logo menu through each browser workspace on a disposable server."""

import argparse
from pathlib import Path
import sys
from urllib.parse import urlencode
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        assert s.wait_text("drive:search")
        name = f"Switcher {uuid4().hex[:6]}"
        files = s.base + "/api/files"
        query = urlencode({"name": name + ".kanban", "as_is": 1})
        response = s.pg.request.post(files + "?" + query, data={"columns": [{"name": "To do", "limit": None, "cards": []}]})
        assert response.ok
        existing = response.json()["id"]

        def select(app, point="workspace:switch"):
            s.click_text(point)
            assert all(s.wait_text(f"workspace:{name}", secs=5) for name in ("drive", "photos", "kanban"))
            s.click_text(f"workspace:{app}")

        assert "drive:photo_mode" not in s.snapshot("targets")
        select("photos", "workspace:arrow")
        assert s.wait_text("photo-exit")
        assert s.snapshot("home.photos.folder") == "ada"
        select("kanban")
        assert s.wait_text(f"kanban:open:{existing}")
        s.click_text(f"kanban:open:{existing}")
        assert s.wait_text("kanban:add:0")

        select("photos")
        assert s.wait_text("photo-exit")
        select("drive")
        assert s.wait_text("drive:search")
        select("kanban")
        assert s.wait_text("kanban:new-board")
        s.click_text("kanban:new-board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name + " New")
        s.click_text("kanban:create")
        assert s.wait_text("kanban:add:0")
        assert any(row["name"] == name + " New.kanban" for row in s.pg.request.get(files).json()["files"])
        select("drive")
        assert s.wait_text("drive:search")
        print(f"PASS {browser}: logo and arrow switched among three apps, with existing and new boards", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-workspace-menu-input", env="set -o pipefail &&"))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
