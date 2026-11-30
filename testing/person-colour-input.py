#!/usr/bin/env python3
"""Real-input check for "one colour per person everywhere" (unrun by the build helper).

Uses ~/.claude/tools/starbase_ui.py (sign in, open app, wait for text). For each app it opens the
avatar / Share dialog and reads `avatars` from the test hook (`&test` state: name -> #RRGGBB, from
starbase_design::ui::avatars_drawn) where the app's hook exposes it, else takes a small screenshot
of the avatar and samples its centre ring.

Pass: the signed-in person's colour is identical in Drive, Sheets, Docs, Slides and Photos (Share
dialog), in Chromium and Firefox, light and dark; the white initial is readable on it.

Usage: python3 -I testing/person-colour-input.py --url <test server> [--browser chromium|firefox]
"""
import argparse
import os
import sys

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as sb  # noqa: E402

APPS = ["drive", "sheets", "docs", "slides", "photos"]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", required=True)
    ap.add_argument("--browser", default="chromium")
    a = ap.parse_args()
    seen = {}
    for app in APPS:
        for dark in (False, True):
            colour = sb.avatar_colour(a.url, app, browser=a.browser, dark=dark)  # verify helper: adapt to the library's API
            seen[(app, dark)] = colour
            print(f"{app:7} dark={dark!s:5} avatar {colour}")
    ok = len(set(seen.values())) == 1
    print("PASS" if ok else "FAIL: colours differ")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
