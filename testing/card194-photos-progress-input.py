#!/usr/bin/env python3
"""Real-input check of card 194: the Photos home progress line and the People time left, Chromium + Firefox.
Run:  python3 testing/card194-photos-progress-input.py <TESTN> [chromium|firefox]   (ships itself to CT105)
Test data: pictures must still be pending when it runs (seed ada's library first:
  seed.py --set oneday ...); if GET api/photos/background says no phase, it FAILS (never a silent pass).
Per browser, at 1280 and 960 wide:
 1. the line beside the count reads the words the server's own answer gives (phase, left), one of the shortened variants;
 2. it is level with Slideshow (same y, 1 px) and left of it.
 Smoke: wheel-scroll the grid, click tile 0 (viewer opens), Escape closes it.
 3. People tab: the scan line carries 'left' when the server gives an eta.
Keep at merge: no (one-off for card 194). Shots: c194-<browser>-<w>.png. Exit 1 on any FAIL."""
import os, sys, time, json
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


def find_progress(o):
    """First string under a key named progress in the snapshot (the Photos head's line)."""
    if isinstance(o, dict):
        if isinstance(o.get("progress"), str):
            return o["progress"]
        for v in o.values():
            r = find_progress(v)
            if r:
                return r
    elif isinstance(o, list):
        for v in o:
            r = find_progress(v)
            if r:
                return r
    return None


def bg(s):
    return json.loads(s.pg.evaluate("fetch('api/photos/background',{credentials:'same-origin'}).then(r=>r.text())"))


def run(s, b):
    s.sign_in("ada")
    s.open("drive", tab="photos")
    # Wait until the server knows a time left (it needs some finished work for a rate).
    s.wait_for(lambda: bool(bg(s).get("eta")), secs=120)
    for w in (1280, 960):
        s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(3)
        a = bg(s)
        print(f"{b} {w}: pictures left at check = {a.get('left')}", flush=True)
        if not check(bool(a.get("phase")), f"{b} {w}: server reports background work ({a})"):
            s.shot(f"c194-{b}-{w}"); continue
        s.wait_for(lambda: find_progress(s.snapshot()) is not None, secs=40)
        line = find_progress(s.snapshot()) or ""
        left = f"{a.get('left', 0):,}"
        print(f"{b} {w}: line = {line!r}", flush=True)
        check(left in line, f"{b} {w}: line carries the server's count {left}")
        t = tg(s); p, sl = t.get("photos:scope:progress"), t.get("photos:slideshow")
        if check(p is not None and sl is not None, f"{b} {w}: progress and Slideshow have targets"):
            check(abs(float(p[1]) - float(sl[1])) <= 1.0, f"{b} {w}: level with Slideshow ({p[1]} vs {sl[1]})")
            check(float(p[0]) < float(sl[0]), f"{b} {w}: left of Slideshow ({p[0]} < {sl[0]})")
        s.shot(f"c194-{b}-{w}")
    # People
    s.hook("home:photos:tab", tab="people"); time.sleep(4)
    s.wait_for(lambda: isinstance(s.snapshot("home.photos.people.scan"), str), secs=30)
    sc = s.snapshot("home.photos.people.scan")
    print(f"{b}: pictures left at People check = {bg(s).get('left')}", flush=True)
    print(f"{b}: people scan = {sc!r}", flush=True)
    check(isinstance(sc, str) and "left" in sc, f"{b}: People scan line shows time left")
    s.shot(f"c194-{b}-people")
    # Smoke (after the time-left checks: the scan may finish meanwhile)
    s.hook("home:photos:tab", tab="photos"); time.sleep(3)  # back to the grid: tile 0 lives there
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2)
    s.pg.mouse.move(700, 450); s.pg.mouse.wheel(0, 600); time.sleep(1); s.pg.mouse.wheel(0, -2000); time.sleep(1)
    t0 = tg(s).get("photos:tile:0")
    if check(t0 is not None, f"{b}: tile 0 present"):
        s.pg.mouse.click(float(t0[0]), float(t0[1])); time.sleep(2)
        check(bool(s.snapshot("home.photos.viewer")), f"{b}: clicking a picture opens it")
        s.pg.keyboard.press("Escape"); time.sleep(1)
        check(not s.snapshot("home.photos.viewer"), f"{b}: Escape closes it")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            run(s, b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c194", shots_to=os.path.expanduser("~/.cache/starbase-shots/b194")))
