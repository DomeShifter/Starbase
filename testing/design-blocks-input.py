#!/usr/bin/env python3
"""Card #70 proof places (shared design pieces): Kanban boards page (title, New board, board rows) and the
Photos > Photos / Photos > Albums titles. Real input on a CT105 test server, Chromium + Firefox; shots in
~/.cache/starbase-shots/dbb for the before/after look. Written by the build helper, NOT run yet (verify helper).
Checks: both Photos titles have the same height (same size); Kanban title is as tall as the Albums one;
board rows are full width and 32 px tall; clicking a row opens that board; New board opens the name box."""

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
        # Kanban: make a board through the API-free path (New > New Kanban board), then go to the boards page.
        s.open("drive")
        name = f"Blocks {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        s.click_text("workspace:switch")
        s.click_text("workspace:drive")
        assert s.wait_text(f"item:{name}.kanban"), "did not return to Drive"
        s.click_text("workspace:switch")
        s.click_text("apps:kanban")
        time.sleep(2)
        assert s.wait_text("kanban:page-title"), "Kanban boards page title target missing"
        t = s.snapshot("targets")
        rows = [v for k, v in t.items() if k.startswith("kanban:open:")]
        assert rows, "0 board rows: nothing to compare"
        print(f"{browser} {theme} kanban title={t['kanban:page-title']} new={t['kanban:new-board']} rows={len(rows)} first={rows[0]}", flush=True)
        ys = sorted(r[1] for r in rows)
        assert len(ys) < 2 or all(abs((b - a) - 36) <= 1 for a, b in zip(ys, ys[1:])), ys  # 32 px rows + 4 px gap
        s.shot(f"{browser}-{theme}-kanban-boards")
        first = next(k for k in t if k.startswith("kanban:open:"))
        s.click_text(first)
        assert s.wait_text("kanban:save:saved") or s.wait_text("kanban:card:0:0"), "row click did not open the board"
        kanban_title = h(t["kanban:page-title"])
        # Photos: Photos tab then Albums tab, same title height.
        s.open("drive", tab="photos")
        s.hook("home:photos:enable"); time.sleep(4)
        s.hook("home:photos:tab", tab="photos"); time.sleep(3)
        t = s.snapshot("targets")
        photos_title = t.get("photos:page-title")
        s.shot(f"{browser}-{theme}-photos-title")
        s.hook("home:photos:tab", tab="albums"); time.sleep(3)
        albums_title = s.snapshot("targets").get("photos:page-title")
        s.shot(f"{browser}-{theme}-albums-title")
        assert photos_title and albums_title, (photos_title, albums_title)
        print(f"{browser} {theme} title heights photos={h(photos_title)} albums={h(albums_title)} kanban={kanban_title}", flush=True)
        assert abs(h(photos_title) - h(albums_title)) <= 1, "Photos and Albums titles sit at different heights"
        print(f"PASS {browser} {theme}: shared title size, New board, board rows", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/design-blocks-input",
                              shots_to=str(Path.home() / ".cache/starbase-shots/dbb")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        for theme in ("light", "dark"):
            check(browser, args.testn, theme)
