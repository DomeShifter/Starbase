#!/usr/bin/env python3
"""Real-input check of card 167: Escape in a text box cancels the edit and never closes the panel (shared check
starbase_design::typing). Run:  python3 testing/card167-escape-typing-input.py <TESTN> [chromium|firefox]
Test data: ada's library has pictures (seed: testing/seed.py --password adapassword --set oneday, as the card 181 scripts).
Main path: open a picture, open Info, click the Title box, type, Escape -> Info STAYS open and the box is left;
second Escape -> Info closes (or the viewer takes it). Smoke: wheel-scroll the grid, click into the main content, type.
Shots: c167-<browser>-*.png. Exit 1 on any FAIL."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def tg(s):
    try:
        return s.snapshot("targets") or {}
    except Exception:
        return {}


def info_open(s):
    return "viewer:info-panel" in tg(s)


def run(b, testn):
    with Session(b, testn=testn, outdir="shots", theme="dark") as s:
        s.sign_in("ada")
        s.open("drive", tab="photos")
        s.wait_for(lambda: "photos:tile:0" in tg(s), secs=40)
        # smoke: wheel-scroll the grid, then back, click tile 0 (opens the viewer)
        s.pg.mouse.move(700, 450)
        first = tg(s)["photos:tile:0"]
        s.pg.mouse.wheel(0, 600); time.sleep(1)
        s.pg.mouse.wheel(0, -20000); time.sleep(1.5)
        check(tg(s).get("photos:tile:0") is not None, f"{b}: grid still shows tile 0 after wheel scroll (was {first})")
        s.click("photos:tile:0", expect=lambda: s.snapshot("home.photos"))
        if not check(s.wait_for(lambda: "viewer:info" in tg(s), secs=20), f"{b}: viewer open with an Info button"):
            return
        if not info_open(s):
            s.click_text("viewer:info"); time.sleep(1.5)
        check(info_open(s), f"{b}: Info panel open")
        s.need_text("viewer:info:field:title")
        s.click_text("viewer:info:field:title"); time.sleep(0.8)
        name = s.unique("Title")
        s.pg.keyboard.type(name, delay=40); time.sleep(0.8)
        s.shot(f"c167-{b}-typing")
        s.pg.keyboard.press("Escape"); time.sleep(1.2)
        check(info_open(s), f"{b}: Escape in the Title box left the box, Info panel STILL open")
        check(tg(s).get("viewer:info-panel") is not None and "viewer:info:close" in tg(s), f"{b}: Info close button still drawn")
        s.shot(f"c167-{b}-after-escape")
        s.pg.keyboard.press("Escape"); time.sleep(1.2)
        check(not info_open(s), f"{b}: second Escape (not typing) closes Info")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    for b in (a[1:] or ["chromium"]):
        run(b, int(a[0]))
    print("FAILS:", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
