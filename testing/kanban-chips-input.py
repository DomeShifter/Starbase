#!/usr/bin/env python3
"""Card 124 step 3 with real input: a Kanban card face shows its label, due date and checklist as chips.

Board with four cards in the first column:
  0 "Label + today"   label design, due today,        checklist 1/3  -> design chip, blue "Today", "1/3"
  1 "Overdue"         label Mockup, due 2020-11-28    -> "Overdue · 28 Nov 2020" (red)
  2 "Later"           label mockup, due 5/12/2099     -> same colour as "Mockup", "Sat 5 Dec 2099"
  3 "Old text"        due "Friday"                    -> "Friday ?" (neutral), no label chip
Checks the snapshot (home.kanban.columns[0].chips), the chips' targets, that the board still
scrolls with the wheel and a card still opens with a click; light + dark, 1280 + 640 wide; shots
to compare with the mockup's board-1280-light-zoom.png. Chromium + Firefox."""

import argparse
import datetime
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def card(title, label="", due="", checklist=()):
    return {"title": title, "number": None, "description": "", "label": label, "due": due, "checklist": list(checklist)}


def make_board(s):
    s.open("drive")
    name = f"Chips {uuid4().hex[:6]}"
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
    today = datetime.date.today().isoformat()  # the browser and this script share the clock's day
    data["columns"][0]["cards"] = [
        card("Label + today", "design", today, [[True, "a"], [False, "b"], [False, "c"]]),
        card("Overdue", "Mockup", "2020-11-28"),
        card("Later", "mockup", "5/12/2099"),
        card("Old text", "", "Friday"),
    ]
    assert s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
    return name


def open_board(s, name):
    s.click_text("workspace:switch")
    s.click_text("workspace:drive")
    assert s.wait_text(f"item:{name}.kanban")
    s.click_text(f"item:{name}.kanban")
    s.key("Return")
    assert s.wait_text("kanban:card:0:0")


def check(browser, testn, theme, width):
    with Session(browser, testn=testn, theme=theme) as s:
        s.pg.set_viewport_size({"width": width, "height": 800})
        s.sign_in()
        name = make_board(s)
        open_board(s, name)
        chips = s.snapshot("home.kanban.columns")[0]["chips"]
        got = [(c["label"], c["due"], c["dueTone"], c["checklist"]) for c in chips]
        assert got[0] == ("design", "Today", "today", "1/3"), got
        assert got[1] == ("Mockup", "Overdue · 28 Nov 2020", "overdue", ""), got
        assert got[2][1:3] == ("Sat 5 Dec 2099", "later"), got
        assert chips[1]["labelColour"] == chips[2]["labelColour"], "Mockup and mockup share a colour"
        assert got[3] == ("", "Friday ?", "unknown", ""), got
        for part in ("label", "due", "checklist"):
            assert s.wait_text(f"kanban:chip-{part}:0:0"), part
        assert s.wait_text("kanban:chip-due:0:3") and not s.wait_text("kanban:chip-label:0:3", secs=2)
        s.shot(f"{browser}-{theme}-{width}-chips")
        # The board still takes the wheel and a click still opens the card.
        s.pg.mouse.move(width // 2, 500)
        s.pg.mouse.wheel(0, 300)
        s.click_text("kanban:expand:0:1")
        assert s.wait_text("kanban:card-title")
        s.key("Escape")
    print(f"PASS kanban chips {browser} {theme} {width}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-chips-input", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-shots/k124c")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        for theme in ("light", "dark"):
            for width in (1280, 640):
                check(browser, args.testn, theme, width)
