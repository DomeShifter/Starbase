#!/usr/bin/env python3
"""Card #80 real input: the photo editor's Save button (open a photo, press E) and the empty Photos page, light
and dark where the app has both (Photos is dark by default; its menu's "Light theme" row switches it).
Run: python3 testing/bb80-editor-save.py --testn 34 [--browser chromium|firefox]   (ships itself to the build box)
Shots go to ~/.cache/starbase-shots/bb80 (compare the branch server with a main server: same script, other --testn)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

if "--remote" not in sys.argv:
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/bb80-ed", shots_to=os.path.expanduser("~/.cache/starbase-shots/bb80")))
a = sys.argv[1:]; testn = int(a[a.index("--testn") + 1])
brs = [a[a.index("--browser") + 1]] if "--browser" in a else ["chromium", "firefox"]
for br in brs:
    with ui.Session(br, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        s.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
        s.hook("home:photos", on=True); time.sleep(3)
        s.hook("home:photos:tab", tab="photos"); time.sleep(4)
        s.hook("home:photos:open", index=0); time.sleep(3)
        s.key("e", settle=2)
        ed = (s.snapshot("home.photos") or {}).get("photo_edit") or {}
        print(br, "editor open:", ed.get("open"), flush=True)
        s.shot(f"{br}-t{testn}-editor-dark")
        s.hook("home:photos:edit:slider", key="contrast", value=30); time.sleep(1)
        s.shot(f"{br}-t{testn}-editor-dark-edited")
