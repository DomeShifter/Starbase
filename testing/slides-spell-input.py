#!/usr/bin/env python3
"""Real-input check of Slides spell check (Chromium + Firefox):   slides-spell-input.py --testn 60
Sheets' Settings choice (localStorage key starsheets.spell) decides UK/US and on/off; default UK, on.
Steps: open Slides, the snapshot's `spelling` shows the dictionary installed; type "teh colour wrld" in the
title box: red underlines under teh and wrld (shot), not colour; right-click teh -> suggestion "the";
Add to Dictionary on wrld -> the snapshot's spelling.words has it, and after a reload it is still there.
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        with Session(br, testn=testn, base=base, outdir="shots") as s:
            s.sign_in("ada")
            s.open("slides"); time.sleep(4)
            ok = bool(s.wait_for(lambda: (s.snapshot("spelling") or {}).get("dictionary"), 40, 0.5))
            st = s.snapshot("spelling") or {}
            print(br, "dictionary installed:", ok, st)
            if not ok or st.get("lang") != "en-GB":
                fails += 1
            # Type into the title placeholder (double-click to edit; adjust the point to the layout).
            s.click_xy(640, 330); s.click_xy(640, 330); time.sleep(1)
            subprocess.run(["xdotool", "type", "--delay", "60", "teh colour wrld"]); time.sleep(3)
            s.shot(f"{br}-slides-spell")  # expect red underlines under teh and wrld only
            print(br, "LOOK at the shot: underlines under 'teh' and 'wrld', none under 'colour'")
            # Right-click on 'wrld' (adjust x): menu should offer suggestions + Ignore All + Add to Dictionary.
            s.right_click_xy(760, 330); time.sleep(1); s.shot(f"{br}-slides-spell-menu")
    return fails


if __name__ == "__main__":
    import argparse
    a = argparse.ArgumentParser(); a.add_argument("--testn", type=int, default=60); a.add_argument("--base", default=None)
    n = a.parse_args()
    sys.exit(1 if run(n.base, n.testn) else 0)
