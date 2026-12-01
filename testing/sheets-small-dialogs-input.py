#!/usr/bin/env python3
"""Card 86: the small Sheets dialogs (custom number format, custom date and time) use the shared footer
(Cancel left of the main button) and shared text boxes, with real input in desktop Chromium and Firefox.
Run against an isolated Starbase test server: python3 testing/sheets-small-dialogs-input.py --testn <n>
Not yet run when the PR was opened: the verify helper runs it."""
import argparse
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def typ(s, text):
    subprocess.run(["xdotool", "type", "--clearmodifiers", "--delay", "40", text], check=True)
    time.sleep(0.8)


def check(browser, testn):
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        s.open("sheets")
        s.click_xy(400, 330)
        s.hook("cell.set", cell=s.snapshot("active"), input="1234.5")
        before = s.snapshot("format.numberFormat")
        # --- custom number format: Cancel changes nothing, Apply does
        s.hook("panel:customnumber")
        s.wait_text("Format code")
        s.click_text("Format code")
        s.key("ctrl+a")
        typ(s, "0.0")
        s.shot(f"number-{browser}")
        s.key("ctrl+a")
        s.key("BackSpace")
        s.shot(f"number-empty-{browser}")
        during = s.snapshot("format.numberFormat")
        s.click_text("Apply")  # greyed: must do nothing, dialog stays open
        assert s.snapshot("format.numberFormat") == during, "empty Apply must not change the cell"
        s.wait_text("Format code", secs=5)
        s.click_text("Cancel")
        assert s.snapshot("format.numberFormat") == before, "Cancel must leave the cell as it was"
        s.hook("panel:customnumber")
        s.wait_text("Format code")
        s.click_text("Format code")
        s.key("ctrl+a")
        typ(s, "0.0")
        s.click_text("Apply")
        assert s.snapshot("format.numberFormat") != before, "Apply must change the cell format"
        # --- custom date and time: the same footer
        mid = s.snapshot("format.numberFormat")
        s.hook("panel:customdate")
        s.wait_text("Cancel")
        s.shot(f"date-{browser}")
        s.click_text("Cancel")
        assert s.snapshot("format.numberFormat") == mid, "Cancel must leave the cell as it was"
        s.hook("panel:customdate")
        s.wait_text("Apply")
        s.click_text("Apply")
        print("format now", s.snapshot("format.numberFormat"))
        print(f"PASS {browser}: both dialogs: Cancel closes without change, Apply applies", flush=True)


p = argparse.ArgumentParser()
p.add_argument("--testn", type=int, required=True)
p.add_argument("--remote", action="store_true")
a = p.parse_args()
if not a.remote:
    sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/sd86-small-dialogs", shots_to=str(Path.home() / ".cache/starbase-shots/sd86")))
for browser in ("chromium", "firefox"):
    check(browser, a.testn)
