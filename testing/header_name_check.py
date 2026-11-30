#!/usr/bin/env python3
"""Real-input check for PR #383 (shared header name). Unrun by the build helper.

For Sheets, Docs and Slides at --url: read the `header:name_text` test-hook target (where the
file name's text starts) and require all three within 1 px. Then in Docs: click the name, type
"Renamed", press Enter, and require the name changed and the page body unchanged; also click
the page, type, and wheel-scroll (smoke rule).
Usage: python3 -I testing/header_name_check.py --url <test server>
"""
import argparse, sys, os
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as sb  # shared click library

ap = argparse.ArgumentParser(); ap.add_argument("--url", required=True); a = ap.parse_args()
xs = {}
with sb.session(a.url) as s:
    for app in ("sheets", "docs", "slides"):
        s.open_app(app)
        xs[app] = s.target(app, "header:name_text")["x"]
    print("name text x:", xs)
    assert max(xs.values()) - min(xs.values()) <= 1.0, f"name text start differs: {xs}"
    s.open_app("docs")
    body = s.snapshot("docs")["body_text"]
    s.click_target("docs", "header:name")
    s.type_text("Renamed"); s.key("Enter")
    s.wait_text("Renamed")
    assert s.snapshot("docs")["body_text"] == body, "typing the name reached the page"
    s.click_content("docs"); s.type_text("x"); s.wheel("docs", 300)
print("PASS")
