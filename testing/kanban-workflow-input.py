#!/usr/bin/env python3
"""Verify Kanban autosave, card controls, drag and the archive on CT105."""

import argparse
import os
from pathlib import Path
import subprocess
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        # Use the LAN origin to exercise the clipboard fallback used on plain HTTP.
        s.base = os.environ.get("SBK_BASE") or sys.exit("SBK_BASE is not set: run through starbase-browser-kit")
        s.sign_in()
        s.open("drive")
        assert not s.pg.evaluate("window.isSecureContext")
        name = f"Workflow {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(row for row in s.pg.request.get(root).json()["files"] if row["name"] == name + ".kanban")
        api = root + "/" + row["id"]

        def board():
            return s.pg.request.get(api).json()

        def clipboard(value):
            subprocess.run(
                ["xclip", "-selection", "clipboard", "-in"], input=value.encode(),
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True, timeout=5,
            )

        def paste_and_copy(target, value):
            s.click_text(target)
            clipboard(value)
            s.key("ctrl+v", settle=0.3)
            s.key("ctrl+a", settle=0.1)
            clipboard("Clipboard sentinel")
            s.key("ctrl+c", settle=0.3)
            copied = subprocess.check_output(["xclip", "-selection", "clipboard", "-out"], timeout=5).decode()
            assert copied == value, (target, copied)

        def card(title, with_detail=False):
            s.click_text("kanban:add:0")
            if with_detail:
                paste_and_copy("kanban:card-title", title)
                paste_and_copy("kanban:card-description", "Long description for the board preview. " * 20 + "End.")
                paste_and_copy("kanban:card-label", "Release")
                paste_and_copy("kanban:card-due", "2026-12-01")
                s.click_text("kanban:add-checklist")
                paste_and_copy("kanban:checklist:0", "Verify the layout")
            else:
                s.click_text("kanban:card-title")
                s.pg.keyboard.type(title)
            s.click_text("kanban:apply-card")
            assert s.wait_text("kanban:save:saved")

        s.click_text("kanban:board-menu")
        assert s.wait_text("kanban:numbering")
        s.click_text("kanban:numbering")
        assert s.wait_for(lambda: board()["numbering"])
        card("First", with_detail=True)
        card("Second")
        assert s.wait_for(lambda: len(board()["columns"][0]["cards"]) == 2), board()
        assert [c["number"] for c in board()["columns"][0]["cards"]] == [1, 2]
        assert s.wait_text("kanban:description-elided:0:0")
        positions = s.snapshot("targets")
        first = positions["kanban:card:0:0"]
        tile1, tile2 = positions["kanban:tile:0:0"], positions["kanban:tile:0:1"]
        assert abs(tile1[0] - tile2[0]) < 1 and tile2[1] > tile1[1], (tile1, tile2)
        assert first[1] > positions["kanban:column-edit:0"][1]
        assert first[1] > positions["kanban:add:0"][1]
        gear, add, count = positions["kanban:column-edit:0"], positions["kanban:add:0"], positions["kanban:count:0"]
        assert gear[0] < add[0] < count[0], (gear, add, count)
        assert "kanban:back" not in positions
        assert positions["kanban:grip:0:0"][0] < first[0] < positions["kanban:expand:0:0"][0]

        s._at(*first)
        subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "125", "1"], check=True)
        assert s.wait_text("kanban:inline-title")
        assert "kanban:apply-card" not in s.snapshot("targets")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type("Renamed")
        s.pg.keyboard.press("Enter")
        assert s.wait_for(lambda: board()["columns"][0]["cards"][0]["title"] == "Renamed")
        assert s.wait_text("kanban:save:saved")
        s.click_text("kanban:search")
        s.pg.keyboard.type("Renamed")
        assert s.wait_for(lambda: "kanban:card:0:1" not in s.snapshot("targets"))
        positions = s.snapshot("targets")
        start = positions["kanban:grip:0:0"]
        end = positions["kanban:drop:1"]
        ox, oy = s.origin()

        def xpoint(point):
            return [str(round(ox + point[0])), str(round(oy + point[1]))]

        middle = ((start[0] + end[0]) / 2, (start[1] + end[1]) / 2)
        subprocess.run(
            ["xdotool", "mousemove", *xpoint(start), "mousedown", "1", "sleep", "0.1",
             "mousemove", *xpoint(middle), "sleep", "0.1", "mousemove", *xpoint(end),
             "sleep", "0.15", "mouseup", "1"],
            check=True,
        )
        assert s.wait_for(lambda: board()["columns"][1]["cards"][0]["title"] == "Renamed")
        assert s.wait_text("kanban:save:saved")

        s.click_text("kanban:search")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.press("Backspace")
        s.click_text("kanban:expand:1:0")
        s.click_text("kanban:move")
        s.click_text("kanban:move-to:2")
        assert s.wait_for(lambda: board()["columns"][2]["cards"][0]["title"] == "Renamed")
        assert s.wait_text("kanban:save:saved")
        s.click_text("kanban:column-edit:2")
        s.click_text("kanban:colour:Blue")
        s.click_text("kanban:column-apply")
        assert s.wait_for(lambda: board()["columns"][2]["colour"] == [44, 104, 198])
        assert s.wait_text("kanban:save:saved")
        s.click_text("kanban:expand:2:0")
        s.click_text("kanban:archive-card")
        assert s.wait_for(lambda: board()["archive"][0]["number"] == 1)
        s.click_text("kanban:archive")
        s.click_text("kanban:delete:0")
        s.click_text("kanban_delete:ok")
        assert s.wait_for(lambda: board()["archive"] == [])
        s.click_text("kanban:archive")
        card("Third")
        assert s.wait_for(lambda: [c["number"] for c in board()["columns"][0]["cards"]] == [2, 3])
        assert s.pg.request.get(api + "/versions").json() == []
        s.click_text("workspace:switch")
        s.click_text("bar:logo"); s.pg.wait_for_timeout(1000); s.click_text("bar:app:drive")
        assert s.wait_text(f"item:{name}.kanban")
        s.click_text("workspace:switch")
        s.click_text("apps:kanban")
        assert s.wait_text("kanban:new-board")
        s.click_text(f"kanban:open:{row['id']}")
        assert s.wait_text("kanban:card:0:1")
        print(f"PASS {browser}: auto save, full-width layout, preview, clipboard, rename, grip drag, move menu, column colour, archive, numbering and reopen", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-workflow-input", env="set -o pipefail &&"))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
