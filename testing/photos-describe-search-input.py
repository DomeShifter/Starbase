#!/usr/bin/env python3
"""Card 144 real-input check: the "Search by description" switch in Settings > Photos > AI tags.

Owner: the switch is shown, OFF by default, with its explanation (1.1 GB, memory, this server
only). A non-owner: the switch is not shown. Off: the Photos search box offers no
"Photos of ..." suggestion. Turning it ON is NOT done here: it would start a 1.1 GB download
(skipped on test boxes; say so in the report).

Usage: python3 -I testing/photos-describe-search-input.py --url <ready: URL> --browser chromium|firefox
Reads state through the &test hook: account.aiTags.describe and photos.describeOn.
"""
import argparse, os, sys
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui  # shared click library (sign in, open app/tab, waitjs)

ap = argparse.ArgumentParser()
ap.add_argument("--url", required=True)
ap.add_argument("--browser", default="chromium")
a = ap.parse_args()
fails = 0
def check(name, ok, got=""):
    global fails
    print(("PASS " if ok else "FAIL ") + name + (f" ({got})" if got else ""))
    fails += 0 if ok else 1

# 1. Owner: Settings > Photos: the describe row is shown, off, with the explanation.
with ui.Session(a.url, browser=a.browser, user="owner") as s:
    s.open_settings("Photos")
    d = s.waitjs("snapshot().account?.aiTags?.describe", timeout=30)
    check("owner sees the switch", bool(d and d.get("shown")), d)
    check("off by default", d and d.get("on") is False, d)
    help_ = (d or {}).get("help", "")
    for w in ("1.1 GB", "memory", "this server only"):
        check(f"explanation mentions {w!r}", w in help_)
    check("switch has a target", s.has_target("settings:ai-describe"))
    # 2. Off: the Photos search offers no descriptive suggestion; typing still works (smoke).
    s.open_app("photos")
    s.type_in_search("red car at night")
    snap = s.waitjs("snapshot().photos", timeout=20) or {}
    check("describe not offered while off", snap.get("describeOn") is False, snap.get("describeOn"))
    check("no 'Photos of' suggestion", not s.has_target("photos:suggest:describe:red car at night"))
# 3. Non-owner: no switch.
with ui.Session(a.url, browser=a.browser, user="second") as s:
    s.open_settings("Photos")
    d = s.waitjs("snapshot().account?.aiTags?.describe", timeout=30)
    check("non-owner does not see the switch", d is not None and d.get("shown") is False, d)
print("SKIP turning it on: downloads 1.1 GB (not on test boxes)")
print("RESULT", "PASS" if fails == 0 else f"FAIL ({fails})")
sys.exit(1 if fails else 0)
