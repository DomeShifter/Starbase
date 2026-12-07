#!/usr/bin/env python3
"""Card 309 part B (list E: browser-drawn pixels): the white-sheet "Add more rows" line and the filter menu in dark mode.
Run: starbase-browser-kit run c309b testing/card309b-dark-colours-input.py   (append `firefox` for Firefox)
Takes a shot of each; the unit proof is dark_colours_tests (kittest). Shots are looked at by eye."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

with Session(outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
    s.sign_in("ada")  # test-server owner, as card 167 does
    s.open("sheets"); time.sleep(5)
    k = s.pg.keyboard
    s.pg.mouse.click(300, 300); time.sleep(0.5)
    k.press("Control+Home")
    for row in ("Name\tScore", "Ada\t3", "Bo\t9"):
        k.type(row.split("\t")[0]); k.press("Tab"); k.type(row.split("\t")[1]); k.press("Enter"); k.press("Home")
    k.press("Control+Home"); k.press("Shift+ArrowRight"); k.press("Shift+ArrowDown"); k.press("Shift+ArrowDown")
    k.press("Control+Shift+l"); time.sleep(1); k.press("Control+Home")
    k.press("Alt+ArrowDown"); time.sleep(1.5)
    s.pg.screenshot(path=os.path.join(s.outdir, f"filter-menu-{s.br}.png")); print("shot filter-menu", flush=True)
    k.press("Escape"); k.press("Control+End"); time.sleep(1); k.press("Control+ArrowDown")
    for _ in range(6):
        s.pg.mouse.move(640, 500); s.pg.mouse.wheel(0, 2000); time.sleep(0.4)
    time.sleep(1)
    s.pg.screenshot(path=os.path.join(s.outdir, f"add-rows-{s.br}.png")); print("shot add-rows", flush=True)
