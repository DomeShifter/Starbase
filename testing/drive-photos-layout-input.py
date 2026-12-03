#!/usr/bin/env python3
"""Verify that the Photos switch keeps its position across workspaces."""

import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        targets = lambda: s.snapshot("targets")
        # Card 214: Drive has no Photos mode button; the app switcher (logo, then Photos) opens Photos.
        assert "drive:photo_mode" not in targets(), "Drive still shows the removed Photos mode button"
        assert s.wait_text("account:avatar")
        before = targets()
        s.click_text("bar:logo"); s.pg.wait_for_timeout(1000); s.click_text("bar:app:photos")
        # Card 127 step 1: the web top bar has no "Return to Drive" (photo-exit) any more; the
        # Drive logo top left (bar:logo, then bar:app:drive) goes back to Drive.
        assert s.wait_text("photos:upload")
        after = targets()
        assert "photo-exit" not in after, "Return to Drive is back in the Photos top bar"
        for a, b in (
            (before["account:avatar"], after["account:avatar"]),
            (before["workspace:search"], after["workspace:search"]),
        ):
            assert max(abs(x-y) for x, y in zip(a, b)) < 2, (a, b)
        s.click_text("bar:logo"); s.pg.wait_for_timeout(1000); s.click_text("bar:app:drive")
        assert s.wait_for(lambda: "photos:upload" not in targets(), secs=10), "The Drive logo did not return to Drive"
        print(f"PASS {browser}: apps switcher opens Photos, aligned search and account, Drive logo returns to Drive", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-drive-photos-layout-input", env="set -o pipefail &&"))
    for browser in ("chromium", "firefox"):
        check(browser, args.testn)
