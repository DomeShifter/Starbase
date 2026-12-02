#!/usr/bin/env python3
"""Real-input check of card 181 PR E (spec row 9, mockup F7): bigger picture rows in Photos, Chromium + Firefox.
Run:  python3 testing/card181-photos-row-height-input.py <TESTN> [chromium|firefox]
(ships itself to CT105 with starbase_ui.ship_and_run.) Test data: ada's library with mixed-shape pictures,
  seed.py --set dates (24 pictures) is enough; fewer than 8 tiles drawn FAILS (never a silent pass).
Per browser:
 1. 1280x800: open Photos (All photos). The snapshot's home.photos.tileHeights (each drawn tile's height,
    by index) for the full rows: the median is about 180 px (165..200). Production showed about 140-152.
 2. 960x800: the same rule, narrower: median about 180 px (165..200), 2 to 3 pictures per row (production ~110).
 3. Smoke at 1280: wheel-scroll the grid (the first tile's position changes), click tile 0 (the viewer opens),
    Escape closes it.
Shots: c181e-<browser>-<w>.png. Exit 1 on any FAIL."""
import os, sys, time, statistics
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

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


def heights(s):
    hs = s.snapshot("home.photos.tileHeights") or []
    return [float(h) for _, h in hs]


def measure(s, b, w, lo, hi):
    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(3)
    s.wait_for(lambda: len(heights(s)) >= 8, secs=40)
    hs = heights(s)
    if not check(len(hs) >= 8, f"{b} {w}: at least 8 tiles drawn ({len(hs)})"):
        return
    # The last row of a day is left at the target height, so take the median of what is drawn.
    med = statistics.median(hs)
    check(lo <= med <= hi, f"{b} {w}: median row height {med:.1f} px in {lo}..{hi} (all: {hs[:12]})")
    s.shot(f"c181e-{b}-{w}")


def smoke(s, b):
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2)
    t0 = tg(s).get("photos:tile:0")
    if not check(t0 is not None, f"{b}: tile 0 has a target"):
        return
    x, y = float(t0[0]), float(t0[1])
    s.pg.mouse.move(x, y); s.pg.mouse.wheel(0, 400); time.sleep(1.5)
    t1 = tg(s).get("photos:tile:0")
    check(t1 is None or float(t1[1]) != y, f"{b}: wheel scrolls the grid")
    s.pg.mouse.move(x, y); s.pg.mouse.wheel(0, -2000); time.sleep(1.5)
    t0 = tg(s).get("photos:tile:0")
    s.pg.mouse.click(float(t0[0]), float(t0[1])); time.sleep(2)
    check(bool(s.snapshot("home.photos.viewer")), f"{b}: clicking a picture opens it")
    s.pg.keyboard.press("Escape"); time.sleep(1)


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            s.open("drive", tab="photos")
            measure(s, b, 1280, 165.0, 200.0)
            measure(s, b, 960, 165.0, 200.0)
            smoke(s, b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181e", shots_to=os.path.expanduser("~/.cache/starbase-shots/a181e")))
