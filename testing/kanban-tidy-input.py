#!/usr/bin/env python3
"""Look at the Kanban board tidy (gear, +, counter pill, left titles, no Return to Drive) in light theme on CT105."""

import argparse
from pathlib import Path
import subprocess
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in()
        s.open("drive")
        name = f"Tidy {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
        api = root + "/" + row["id"]
        got = s.pg.request.get(api)
        data = got.json()
        assert len(data["columns"]) == 3, len(data["columns"])
        card = lambda t: {"title": t, "number": None, "description": "", "label": "", "due": "", "checklist": []}
        data["columns"][0]["limit"] = 1
        data["columns"][0]["cards"] = [card("Short"), card("A much longer card title to check alignment")]
        data["columns"][1]["cards"] = [card("Middle")]
        put = s.pg.request.put(api, data=data, headers={"If-Match": row["version"]})
        assert put.ok, (put.status, put.text()[:200])
        # Back to Drive through the app switcher, then reopen from Drive.
        s.click_text("workspace:switch")
        s.click_text("bar:logo"); s.pg.wait_for_timeout(1000); s.click_text("bar:app:drive")
        assert s.wait_text(f"item:{name}.kanban"), "app switcher did not return to Drive"
        s.click_text(f"item:{name}.kanban")
        s.key("Return")
        assert s.wait_text("kanban:card:0:1")
        t = s.snapshot("targets")
        gear, add, count = t["kanban:column-edit:0"], t["kanban:add:0"], t["kanban:count:0"]
        assert gear[0] < add[0] < count[0], (gear, add, count)
        assert "kanban:back" not in t
        print(f"{browser} targets gear={gear} add={add} count={count} card={t['kanban:card:0:0']} long={t['kanban:card:0:1']}", flush=True)
        ox, oy = s.origin()
        for label, point in (("gear", gear), ("add", add)):
            subprocess.run(["xdotool", "mousemove", str(round(ox + point[0])), str(round(oy + point[1]))], check=True)
            s.pg.wait_for_timeout(1800)
            s.shot(f"{browser}-hover-{label}")
        subprocess.run(["xdotool", "mousemove", str(round(ox + 5)), str(round(oy + 700))], check=True)
        s.pg.wait_for_timeout(500)
        s.shot(f"{browser}-board")
        s.click_text("kanban:column-edit:0")
        assert s.wait_text("kanban:column-apply"), "gear did not open column settings"
        s.shot(f"{browser}-column-settings")
        s.key("Escape")
        s.click_text("kanban:add:0")
        assert s.wait_text("kanban:apply-card"), "+ did not open the new-card editor"
        s.shot(f"{browser}-new-card")
        print(f"PASS {browser}: tidy layout, tooltips hovered, gear and + open their editors, switcher returns to Drive", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-tidy-input", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-shots/kb")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
