#!/usr/bin/env python3
"""Saving over an existing file must name its version: API 428/409/200 checks, then a Kanban
board edited, saved and reopened through the real UI (Docs/Sheets/Slides are clicked by hand, see the PR)."""

import argparse
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        api = s.base + "/api/files"
        name = f"Guard {uuid4().hex[:6]}.docx"
        made = s.pg.request.post(f"{api}?name={name}", data=b"one", headers={"Content-Type": "application/octet-stream"})
        assert made.status == 201, made.status
        fid, v1 = made.json()["id"], made.json()["version"]
        put = lambda h, b: s.pg.request.put(f"{api}/{fid}", data=b, headers={"Content-Type": "application/octet-stream", **h})
        assert put({}, b"x").status == 428, "absent If-Match must be refused"
        assert put({"If-Match": ""}, b"x").status == 428, "empty If-Match must be refused"
        assert put({"If-Match": "0-0"}, b"x").status == 409, "stale version keeps the 409 path"
        assert put({"If-Match": v1}, b"two").status == 200
        assert put({"If-Match": "*"}, b"three").status == 200, "* is an explicit overwrite"
        assert s.pg.request.get(f"{api}/{fid}").body() == b"three"
        s.open("drive")
        board = f"Board {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(board)
        s.click_text("kanban:create")
        s.click_text("kanban:add:0")
        s.click_text("kanban:card-title")
        s.pg.keyboard.type("Keep me")
        s.click_text("kanban:apply-card")
        assert s.wait_text("kanban:card:0:0")
        assert s.wait_text("kanban:save:saved"), "Kanban save was refused"
        s.pg.reload()
        s.sign_in()
        s.open("drive")
        assert s.wait_text(f"item:{board}.kanban")
        s.click_text(f"item:{board}.kanban")
        s.key("Return")
        assert s.wait_text("kanban:card:0:0"), "the saved card is missing after reload"
        print(f"PASS {browser}: no/empty If-Match 428, stale 409, match + * 200; Kanban edit survives reload", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-ifmatch-input", env="set -o pipefail &&"))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
