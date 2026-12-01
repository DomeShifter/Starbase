#!/usr/bin/env python3
"""Real-input check for PR #383 (shared header name). Chromium at 1280.

For Sheets, Docs and Slides: read the `header:name_text` test-hook target (where the file
name's text starts, left edge = centre - width/2) and require all three within 1 px. Then in
Docs: click the name, type "Renamed", press Enter; the title must change and the page text must
not contain it.
Usage: python3 -I testing/header_name_check.py --testn <n>
"""
import argparse, os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as sb

ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); a = ap.parse_args()


def left(st, name):
    t = (st.get("targets") or {}).get(name); z = (st.get("target_sizes") or {}).get(name)
    assert t and z, f"no target {name} (targets: {sorted(st.get('targets') or {})[:12]})"
    return t[0] - z[0] / 2


xs = {}
with sb.Session(testn=a.testn) as s:
    s.sign_in("ada")
    for app in ("sheets", "docs", "slides"):
        s.open(app)
        assert s.wait_for(lambda: (s.snapshot().get("targets") or {}).get("header:name_text"), 30), f"{app}: no header:name_text"
        xs[app] = left(s.snapshot(), "header:name_text")
    print("name text x:", xs)
    assert max(xs.values()) - min(xs.values()) <= 1.0, f"name text start differs: {xs}"
    s.open("docs")
    st = s.snapshot(); body, title = st.get("text"), st.get("title")
    s.click_xy(*s.snapshot()["targets"]["header:name"])
    subprocess.run(["xdotool", "key", "--clearmodifiers", "ctrl+a"]); time.sleep(0.3)
    subprocess.run(["xdotool", "type", "--delay", "60", "Renamed"]); time.sleep(0.5)
    s.key("Return")
    st = s.snapshot()
    assert st.get("title") != title and "Renamed" in (st.get("title") or ""), f"name did not change: {title!r} -> {st.get('title')!r}"
    assert st.get("text") == body, "typing the name reached the page"
print("PASS")
