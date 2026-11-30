#!/usr/bin/env python3
"""Card 139 step 1 look-check: Drive in the dark appearance (switch = localStorage starbase_drive_dark): the New
menu, the New folder dialog, Settings > Backups; then Photos (always dark). Shots only; read them.
Run: python3 testing/house-screens-dark-input.py --testn N"""
import sys, time
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

if "--remote" not in sys.argv:
    sys.exit(ship_and_run(str(Path(__file__).resolve()), sys.argv[1:], "/tmp/house-dark", shots_to=str(Path.home() / ".cache/starbase-shots/sb139s1-dark")))
testn = int(sys.argv[sys.argv.index("--testn") + 1])
for br in ("chromium", "firefox"):
    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        s.open("drive")
        s.pg.evaluate("localStorage.setItem('starbase_drive_dark','1')")
        s.open("drive"); time.sleep(2)
        s.shot(f"{br}-drive-dark")
        s.click_text("New"); time.sleep(1); s.shot(f"{br}-new-menu-dark")
        try:
            s.click_text("New folder"); time.sleep(1); s.shot(f"{br}-new-folder-dark")
        except Exception as e:
            print("no New folder click", e)
        s.key("Escape")
        s.hook("home:photos", on=True); time.sleep(4); s.shot(f"{br}-photos")
print("DONE")
