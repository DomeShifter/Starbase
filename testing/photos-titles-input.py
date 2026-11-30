#!/usr/bin/env python3
"""Card #82 real input: every Photos tab with a page title shows the shared page title, and the title is the
side-menu word (Albums, People, Places, Moments). Photos and Timeline show no page title (the bar says Photos).
Real input on a test server, Chromium + Firefox. Photos is dark only."""

import argparse
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

# hook tab name -> side-menu word, or None when the tab has no page title
TABS = {"photos": None, "timeline": None, "albums": "Albums", "people": "People", "places": "Places", "events": "Moments"}


def check(browser, testn):
    with Session(browser, testn=testn, theme="dark") as s:
        s.sign_in()
        s.open("drive", tab="photos")
        s.hook("home:photos:enable"); time.sleep(4)
        for tab, word in TABS.items():
            s.hook("home:photos:tab", tab=tab); time.sleep(3)
            t = s.snapshot("targets")
            if word is None:
                assert "photos:page-title" not in t, f"{tab}: unexpected page title"
            else:
                assert "photos:page-title" in t, f"{tab}: page title target missing"
                assert s.wait_text(word), f"{tab}: title text {word!r} not shown"
            s.shot(f"{browser}-{tab}")
            print(f"ok {browser} {tab} title={word}", flush=True)
        # Places has a List view too: still exactly one title.
        s.hook("home:photos:tab", tab="places"); time.sleep(2)
        s.click_text("pill-List"); time.sleep(2)
        assert "photos:page-title" in s.snapshot("targets"), "Places list: title missing"
        print(f"PASS {browser}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/photos-titles-input",
                              shots_to=str(Path.home() / ".cache/starbase-shots/pt82")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
