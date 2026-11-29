#!/usr/bin/env python3
"""Real-input check of the Kanban logo: header logo, tab icon/title, .kanban file icon (not run by the builder)."""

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
        tab = lambda: s.pg.evaluate("[document.title, document.getElementById('tab_icon_svg').getAttribute('href')]")
        assert tab() == ["Starbase Drive", "stardrive.svg"], tab()
        name = f"Logo {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:add:0")
        assert "kanban-logo" in s.snapshot("targets"), "header logo target missing"
        assert s.wait_for(lambda: tab() == ["Starbase Kanban", "starkanban.svg"]), tab()
        s.shot(f"{browser}-kanban-logo-0-board")
        for suffix in ("svg", "ico"):
            assert s.pg.request.get(f"{s.base}/starkanban.{suffix}").ok, suffix
        s.click_text("kanban:back")
        assert s.wait_text(f"item:{name}.kanban")
        assert s.wait_for(lambda: tab() == ["Starbase Drive", "stardrive.svg"]), tab()
        s.shot(f"{browser}-kanban-logo-1-drive-list")  # the board's file row shows the teal logo
        # nothing else changed: Sheets and Docs keep their own tab icons
        for app in ("sheets", "docs"):
            s.open(app)
            got = s.pg.evaluate("[document.title, [...document.querySelectorAll('link[rel=icon]')].map(l => l.getAttribute('href'))]")
            print(browser, app, got, flush=True)
            assert not any("kanban" in h for h in got[1]) and "Kanban" not in got[0], got
            s.shot(f"{browser}-kanban-logo-2-{app}")
        print(f"PASS {browser}: Kanban logo in header, tab and file list", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-kanban-logo-input", shots_to=str(Path.home() / ".cache/starbase-shots/lgo"), env="set -o pipefail &&"))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
