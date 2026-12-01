#!/usr/bin/env python3
"""Real-input check of card 181's two Photos bug fixes, Chromium + Firefox, 640 and 1280 wide (dark).
Run:  python3 testing/card181-photos-bugs-input.py <TESTN> [chromium|firefox]
(ships itself to CT105 with starbase_ui.ship_and_run; the test server must be up with ada's seeded pictures,
 some of them in SUBFOLDERS of ada's Photos folder and at least one with a GPS position.)
Per browser and width:
 1. Fresh load of Drive > Photos (no clicks): the Library lists pictures at once (a photos:tile:0 target),
    "No photos yet" / "Show all photos" never shows, and the snapshot scope is the Library (all).
 2. Open the picture with a position, press Info (viewer:info), wheel-scroll the Info panel down:
    the map target (viewer:info:map) and its pin (viewer:info:map:pin) stay below the panel's heading
    (or are gone once scrolled away); they never sit over the "Info" title.
Shots: c181-<browser>-<w>-first-load.png, -info-scrolled.png. Exit 1 on any FAIL. Unrun when written (build helper)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)


def tg(s): return s.snapshot("targets") or {}


def rect(t):  # targets are [x, y, w, h]
    return t if isinstance(t, (list, tuple)) else [t["x"], t["y"], t["w"], t["h"]]


def run(s, browser, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    s.open("drive", tab="photos")
    ok = s.wait_for(lambda: "photos:tile:0" in tg(s), secs=30)
    t = tg(s)
    check(bool(ok) and "empty:Show all photos" not in t, f"{browser} {w}: fresh load lists the Library")
    check(s.snapshot("home.photos.libraryView") is True, f"{browser} {w}: scope is the Library")
    s.shot(f"c181-{browser}-{w}-first-load")
    # A picture with a position: Info shows the map. Seeded GPS pictures sort first by name "gps"; else try tiles.
    for i in range(12):
        key = f"photos:tile:{i}"
        if key not in tg(s):
            break
        s.click_text(key); s.wait_for(lambda: bool(s.snapshot("home.photos.viewer")), secs=20); time.sleep(1)
        if "viewer:info:map" not in tg(s):
            s.click_text("viewer:info"); time.sleep(2)
        if "viewer:info:map" in tg(s):
            break
        s.key("Escape"); time.sleep(1)
    t = tg(s)
    if not check("viewer:info:map" in t, f"{browser} {w}: a picture with a map in Info"):
        return
    m = rect(t["viewer:info:map"])
    s.mouse_wheel(m[0] + m[2] / 2, m[1] + m[3] / 2, 0, 400); time.sleep(1)
    t = tg(s)
    head = rect(t["viewer:info:close"]) if "viewer:info:close" in t else None
    pin = t.get("viewer:info:map:pin")
    top = head[1] + head[3] if head else 0
    check(pin is None or rect(pin)[1] >= top - 1, f"{browser} {w}: scrolled pin stays below the Info heading ({pin} vs {top})")
    s.shot(f"c181-{browser}-{w}-info-scrolled")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        for w in (640, 1280):
            with Session(b, testn=testn, outdir="shots", theme="dark") as s:
                s.sign_in("ada")
                run(s, b, w)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181", shots_to=os.path.expanduser("~/.cache/starbase-shots/f181")))
