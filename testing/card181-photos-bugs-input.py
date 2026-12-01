#!/usr/bin/env python3
"""Real-input check of card 181's two Photos bug fixes, Chromium + Firefox, 640 and 1280 wide (Photos is always dark).
Run:  python3 testing/card181-photos-bugs-input.py <TESTN> [chromium|firefox]
(ships itself to CT105 with starbase_ui.ship_and_run.) Test data, ada's My Files with NO pictures at its top level:
  seed.py --set dates (24 pictures, folder seed-dates) and --set gps (folder seed-gps, pictures with a position).
Per browser and width:
 1. App switcher: fresh Drive > header app switcher's Photos entry (workspace:photos), real clicks:
    with no further clicks the Library lists pictures (photos:tile:0), "Show all photos" never shows, libraryView.
 2. Drive's Photos switch: in Drive's seed-gps folder press the real "Photos" switch: same checks, and the
    Library holds more pictures than that one folder (it is every picture, not the folder).
 3. Search "lon" (London pictures, with GPS), open one, Info, wheel-scroll the Info panel in small steps: the map's
    pin target (viewer:info:map:pin) never sits above the bottom of the Info heading row (viewer:info:close).
 4. Smoke (1280): wheel-scroll the grid (view changes), click the search box and type (query matches).
Shots: c181-<browser>-<w>-*.png. Exit 1 on any FAIL; missing data FAILS (never a silent pass)."""
import os, sys, time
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


def ph(s):
    try:
        return s.snapshot("home.photos") or {}
    except Exception:
        return {}


def pt(t):  # targets are the centre point [x, y] of their rect
    return float(t[0]), float(t[1])


def library_checks(s, b, w, how):
    ok = s.wait_for(lambda: "photos:tile:0" in tg(s), secs=40)
    t = tg(s); p = ph(s)
    check(bool(ok), f"{b} {w} {how}: pictures listed with no clicks (count={p.get('count')})")
    check("empty:Show all photos" not in t, f"{b} {w} {how}: no 'Show all photos' button")
    lv = (p.get("tree") or {}).get("libraryView")
    check(lv is True, f"{b} {w} {how}: scope is the Library (tree.libraryView={lv}, scope={p.get('scope')})")
    return p.get("count") or 0


def via_switcher(s, b, w):
    # Fresh Drive (files view), then the header app switcher's Photos entry (workspace:photos), real clicks.
    s.pg.set_viewport_size({"width": w, "height": 800})
    s.open("drive"); s.hook("home:photos", on=False); time.sleep(1)
    s.open("drive"); time.sleep(1)  # a fresh page in the files view
    # Drive's switcher shows Drive and Photos as buttons (workspace:<slug>); its apps panel holds the other apps.
    if not check(s.wait_for(lambda: "workspace:photos" in tg(s), secs=10), f"{b} {w} switcher: Photos entry shown"):
        return
    before = s.pg.url
    s.click_text("workspace:photos"); time.sleep(2)
    if s.pg.url != before and "test" not in s.pg.url:  # a page load drops ?test: same address again, with it
        rest = s.pg.url.split("://", 1)[1]
        path = "/" + (rest.split("/", 1)[1] if "/" in rest else "")
        s.open(path=path + ("&test" if "?" in path else "?test"))
    print("switcher url", s.pg.url, flush=True)
    library_checks(s, b, w, "switcher")
    s.shot(f"c181-{b}-{w}-1-switcher")


def via_drive_switch(s, b, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    s.open("drive"); s.hook("home:photos", on=False); time.sleep(1)  # Drive remembers Photos mode: back to files
    s.hook("home:folder", path="ada/seed-gps"); time.sleep(3)
    if not check(s.wait_for(lambda: "drive:photo_mode" in tg(s), secs=20), f"{b} {w} drive: Photos switch shown in seed-gps"):
        return 0
    s.click_text("drive:photo_mode"); time.sleep(2)
    n = library_checks(s, b, w, "drive switch")
    check(n > 20, f"{b} {w} drive switch: the whole Library ({n} > 20), not the seed-gps folder")
    s.shot(f"c181-{b}-{w}-2-drive-switch")
    return n


def info_pin(s, b, w):
    s.click_text("photo-search"); s.pg.keyboard.type("lon", delay=40); time.sleep(2)
    if not check(s.wait_for(lambda: "photos:tile:0" in tg(s), secs=15), f"{b} {w}: search 'lon' finds pictures"):
        return
    s.click_text("photos:tile:0")
    if not check(s.wait_for(lambda: bool(ph(s).get("viewer")), secs=20), f"{b} {w}: viewer opens"):
        return
    time.sleep(1.5)
    if "viewer:info:map" not in tg(s):
        s.click_text("viewer:info"); time.sleep(2)
    t = tg(s)
    if not check("viewer:info:map" in t and "viewer:info:close" in t, f"{b} {w}: Info shows the map ({[k for k in t if k.startswith('viewer:info')][:8]})"):
        s.key("Escape"); return
    check("viewer:info:map:pin" in t, f"{b} {w}: pin shown before the scroll")
    # The close button sits in the Info heading row; the pin (14 px) must stay at least 10 px below its centre.
    top = pt(t["viewer:info:close"])[1] + 10
    x, y = pt(t["viewer:info:map"])
    worst, seen = None, 0
    for step in range(8):  # small steps: catch the in-between position where the pin used to cover the heading
        s.pg.mouse.move(x, max(y, top + 20)); s.pg.mouse.wheel(0, 60); time.sleep(0.6)
        t = tg(s); pin = t.get("viewer:info:map:pin")
        if pin is not None:
            seen += 1; py = pt(pin)[1]
            worst = py if worst is None else min(worst, py)
        if step == 2: s.shot(f"c181-{b}-{w}-3-info-scrolled")
    print(f"pin seen in {seen}/8 scroll steps", flush=True)
    check(worst is None or worst >= top, f"{b} {w}: pin never over the Info heading (min pin y {worst} vs {top})")
    mp = t.get("viewer:info:map")
    check(mp is None or pt(mp)[1] >= top - 10, f"{b} {w}: shown map below the heading ({mp} vs {top})")
    s.key("Escape"); time.sleep(1)


def smoke(s, b, w):
    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1)
    for _ in range(4):  # back out of the viewer (Escape closes Info first, then the viewer)
        if not ph(s).get("viewer"): break
        s.key("Escape"); time.sleep(0.8)
    check(not ph(s).get("viewer"), f"{b} {w} smoke: back on the grid")
    s.click_text("photo-search"); time.sleep(0.8); s.pg.keyboard.press("End")
    for _ in range(6): s.pg.keyboard.press("Backspace"); time.sleep(0.1)
    time.sleep(1.5)
    check(ph(s).get("query") == "", f"{b} {w} smoke: search cleared ({ph(s).get('query')!r})")
    tile = tg(s).get("photos:tile:0")
    if not check(tile is not None, f"{b} {w} smoke: a tile to scroll"):
        return
    before = s.pg.screenshot()
    s.pg.mouse.move(*pt(tile)); s.pg.mouse.wheel(0, 900); time.sleep(1)
    check(s.pg.screenshot() != before, f"{b} {w} smoke: wheel scrolls the grid")
    s.pg.mouse.wheel(0, -3000); time.sleep(0.6)
    s.click_text("photo-search"); s.pg.keyboard.type("york", delay=40); time.sleep(1.2)
    check(ph(s).get("query") == "york", f"{b} {w} smoke: typing reaches search ({ph(s).get('query')!r})")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            for w in (640, 1280):
                via_switcher(s, b, w)
                via_drive_switch(s, b, w)
                info_pin(s, b, w)
            smoke(s, b, 1280)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181", shots_to=os.path.expanduser("~/.cache/starbase-shots/f181")))
