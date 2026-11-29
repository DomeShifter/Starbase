#!/usr/bin/env python3
"""Hover a long (cut off) and a short Kanban card title with the real mouse: long shows exactly one tooltip, short none."""

import argparse
from pathlib import Path
import subprocess
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

LONG = "A very long card title that certainly does not fit in a narrow Kanban column at all"


def tooltips(s):
    return s.snapshot("tooltips")


def hover(s, point):
    ox, oy = s.origin()
    subprocess.run(["xdotool", "mousemove", str(round(ox + point[0])), str(round(oy + point[1]))], check=True)
    s.pg.wait_for_timeout(1800)


def check(browser, testn):
    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in()
        s.open("drive")
        name = f"Tip {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
        api = root + "/" + row["id"]
        data = s.pg.request.get(api).json()
        card = lambda t: {"title": t, "number": None, "description": "", "label": "", "due": "", "checklist": []}
        data["columns"][0]["cards"] = [card("Short"), card(LONG)]
        put = s.pg.request.put(api, data=data, headers={"If-Match": row["version"]})
        assert put.ok, (put.status, put.text()[:200])
        s.click_text("workspace:switch")
        s.click_text("workspace:drive")
        assert s.wait_text(f"item:{name}.kanban")
        s.click_text(f"item:{name}.kanban")
        s.key("Return")
        assert s.wait_text("kanban:card:0:1")
        t = s.snapshot("targets")
        hover(s, (5, 700))
        assert tooltips(s) == 0, tooltips(s)
        for key, want in (("kanban:card:0:0", 0), ("kanban:card:0:1", 1)):
            rect = t[key]
            hover(s, (rect[0] + 20, rect[1] + 4))
            got = tooltips(s)
            s.shot(f"{browser}-{key.replace(':', '-')}")
            assert got == want, f"{key}: {got} tooltips, wanted {want}"
        print(f"PASS {browser}: short title no tooltip, long title exactly one", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-tooltip-input", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-shots/kb")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
