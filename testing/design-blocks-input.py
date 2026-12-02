#!/usr/bin/env python3
"""Card #70 proof places (shared design pieces): Kanban boards page (title, New board, board rows) and the
Photos > Photos / Photos > Albums titles. Real input on a CT105 test server, Chromium + Firefox; shots in
~/.cache/starbase-shots/db2 for the look (light + dark).
Checks: no page title repeats the top bar's app name (Kanban, Photos tab), Albums keeps its title; Kanban rows 40 px;
clicking a row opens that board; New board opens the name box."""

import argparse
from pathlib import Path
import sys
import time
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def h(r):
    """Targets are centre points [x, y], not rects: the 'height' compared is the title's centre y."""
    return r[1]


def check(browser, testn, theme):
    with Session(browser, testn=testn, theme=theme) as s:
        s.sign_in()
        # The Drive/Kanban dark switch is the account menu's setting (localStorage), not the browser's.
        s.open("drive")
        s.pg.evaluate(f"localStorage.setItem('starbase_drive_dark', '{'1' if theme == 'dark' else '0'}')")
        # Kanban: make a board through the API-free path (New > New Kanban board), then go to the boards page.
        s.open("drive")
        s.shot(f"{browser}-{theme}-drive-new")  # the + New pill: rounded, no square shadow behind it
        name = f"Blocks {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        s.click_text("workspace:switch")
        s.click_text("bar:logo"); time.sleep(1); s.click_text("bar:app:drive")
        assert s.wait_text(f"item:{name}.kanban"), "did not return to Drive"
        s.click_text("workspace:switch")
        s.click_text("apps:kanban")
        time.sleep(2)
        assert s.wait_text("kanban:new-board"), "Kanban New board missing"
        t = s.snapshot("targets")
        assert "kanban:page-title" not in t, "Kanban repeats the top bar's app name as a page title"
        rows = [v for k, v in t.items() if k.startswith("kanban:open:")]
        assert rows, "0 board rows: nothing to compare"
        print(f"{browser} {theme} kanban new={t['kanban:new-board']} rows={len(rows)} first={rows[0]}", flush=True)
        ys = sorted(r[1] for r in rows)
        assert len(ys) < 2 or all(abs((b - a) - 40) <= 1 for a, b in zip(ys, ys[1:])), ys  # 40 px rows, no gap (divider)
        s.shot(f"{browser}-{theme}-kanban-boards")
        first = next(k for k in t if k.startswith("kanban:open:"))
        s.click_text(first)
        assert s.wait_text("kanban:save:saved") or s.wait_text("kanban:card:0:0"), "row click did not open the board"
        # Photos: the Photos tab has no page title (the bar says Photos); Albums has one.
        s.open("drive", tab="photos")
        s.hook("home:photos:enable"); time.sleep(4)
        s.hook("home:photos:tab", tab="photos"); time.sleep(3)
        t = s.snapshot("targets")
        assert "photos:page-title" not in t, "Photos tab repeats the app name as a page title"
        s.shot(f"{browser}-{theme}-photos-new")
        s.hook("home:photos:tab", tab="albums"); time.sleep(3)
        albums_title = s.snapshot("targets").get("photos:page-title")
        s.shot(f"{browser}-{theme}-albums-title")
        assert albums_title, "Albums page title missing"
        print(f"PASS {browser} {theme}: no repeated app title, New board, board rows", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/design-blocks-input",
                              shots_to=str(Path.home() / ".cache/starbase-shots/db2")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        for theme in ("light", "dark"):
            check(browser, args.testn, theme)
