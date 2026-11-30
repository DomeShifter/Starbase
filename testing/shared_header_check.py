#!/usr/bin/env python3
"""Real-input check for card "One shared app header" (Sheets, Docs, Slides).

Opens a file in each app at 1280 px (light, then dark), reads the test-hook targets of the
shared header pieces and checks they sit in the same place in all three; then clicks the
account picture and the app icon in each app and waits for the menu / switcher.

Usage: python3 -I testing/shared_header_check.py --url <test server URL>
Uses the shared click library ~/.claude/tools/starbase_ui.py. UNRUN: the helper calls below
(open_app, targets, click_target, wait_text, key) name the steps; map them onto that library's
real functions when running it (it ships scripts to the build box with ship_and_run).
"""
import argparse
import os
import sys

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as sb  # noqa: E402

SHARED = ["bar:logo", "header:name", "bar:save", "bar:search", "bar:share", "bar:account"]
APPS = ["sheets", "docs", "slides"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", required=True)
    ap.add_argument("--browser", default="chromium", choices=["chromium", "firefox"])
    a = ap.parse_args()
    bad = []
    for dark in (False, True):
        seen = {}
        for app in APPS:
            page = sb.open_app(a.url, app, browser=a.browser, width=1280, dark=dark, new_file=True)
            t = sb.targets(page)
            seen[app] = {k: t.get(k) for k in SHARED}
            sb.click_target(page, "bar:account")
            sb.wait_text(page, "Hi, ")
            sb.key(page, "Escape")
            sb.click_target(page, "bar:logo")
            sb.wait_text(page, "Starbase apps")
            sb.key(page, "Escape")
        for k in SHARED:
            vals = {app: seen[app][k] for app in APPS}
            if len({str(v) for v in vals.values()}) != 1:
                bad.append(f"dark={dark} {k}: {vals}")
    print("PASS" if not bad else "FAIL\n" + "\n".join(bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
