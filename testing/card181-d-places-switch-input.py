#!/usr/bin/env python3
"""Real-input check of card 181 PR D (spec row 6, mockup F6): Places uses the SHARED List | Map switch
(house::segmented) at the right end of the "Places" title row, in both views; the hand-made switch
inside the map is gone; the map keeps its round +, -, fit buttons. Desktop, 1280 and 960 wide.
Seed first (gps set):  python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run:  testing/card181-d-places-switch-input.py TESTN [browsers] [widths, default 1280,960]   (ships itself to the browser box)
Reads home.photos.map: "title" and "switch" rects (x, y, w, h), "list", "view", "controls".
 1. Open Places (side menu photos:menu:view:places). Map view: switch centre y == title centre y
    (+-2 px), switch right end near the page right, switch bottom above the map top; round
    places:zoom-in / zoom-out / fit-all still shown; no switch inside the map.
 2. Click places:switch-list: list is true, place cards (places:card:<name>) shown, switch still
    level with the title and at the same x (+-2 px) as in Map view.
 3. Click places:switch-map: list is false, map markers back. Then places:switch-list again.
 4. Click the first places:card:<name>: its pictures open (home.photos.count > 0).
 5. Smoke: type in the search box, wheel-scroll the map.
Exit 1 on any FAIL; missing data (no place cards, no markers) FAILS. Shots: c181d-<browser>-<w>-*."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def snap(s, key):
    try:
        return s.snapshot(key) or {}
    except Exception:
        return {}


def wait(cond, secs=10):
    end = time.time() + secs
    while time.time() < end:
        if cond():
            return True
        time.sleep(0.3)
    return False


def level(sw, t):
    return bool(sw and t) and abs((sw[1] + sw[3] / 2) - (t[1] + t[3] / 2)) <= 2


def run(s, b, w):
    m = lambda: snap(s, "home.photos.map")
    tg = lambda: snap(s, "targets")
    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    s.click_text("photos:menu:view:places"); time.sleep(2.5)
    if m().get("list"):
        s.click_text("places:switch-map"); time.sleep(2)
    if not check(wait(lambda: m().get("loaded") and m().get("stacks"), 60), f"{b} {w}: map shows markers (seed --set gps)"):
        return
    st = m(); sw, t, view = st.get("switch"), st.get("title"), st.get("view")
    s.shot(f"c181d-{b}-{w}-1-map")
    check(level(sw, t), f"{b} {w} map: switch level with the title {sw} {t}")
    check(sw and view and sw[0] + sw[2] > view[0] + view[2] - 30, f"{b} {w} map: switch at the right end {sw} {view}")
    check(sw and view and sw[1] + sw[3] <= view[1] + 1, f"{b} {w} map: switch above the map, not inside it")
    names = [c["name"] for c in st.get("controls") or []]
    check(all(n in names for n in ("zoom-in", "zoom-out", "fit-all")), f"{b} {w} map: round buttons kept {names}")
    map_x = sw[0] if sw else None

    s.click_text("places:switch-list")
    ok = check(wait(lambda: m().get("list") is True), f"{b} {w}: List click shows the list")
    cards = sorted(k for k in tg() if k.startswith("places:card:"))
    check(bool(cards), f"{b} {w} list: place cards named ({cards[:3]})")
    st = m(); sw, t = st.get("switch"), st.get("title")
    s.shot(f"c181d-{b}-{w}-2-list")
    check(ok and level(sw, t), f"{b} {w} list: switch level with the title {sw} {t}")
    check(sw and map_x is not None and abs(sw[0] - map_x) <= 2, f"{b} {w} list: switch in the same place as in Map {sw} vs x={map_x}")

    s.click_text("places:switch-map")
    check(wait(lambda: m().get("list") is False and bool(m().get("stacks")), 10), f"{b} {w}: Map click returns to the map")
    s.click_text("photo-search"); s.key("a"); time.sleep(1.5)
    check(bool(snap(s, "home.photos").get("searching")), f"{b} {w}: typing in the search box searches")
    s.key("BackSpace"); time.sleep(1.5)
    view = m().get("view")
    if view:
        z0 = m().get("zoom")
        s._at(view[0] + view[2] / 2, view[1] + view[3] / 3)
        for _ in range(3):
            subprocess.run(["xdotool", "click", "4"], check=True); time.sleep(0.2)
        time.sleep(1)
        check(m().get("zoom") != z0, f"{b} {w}: wheel over the map zooms it")
    s.click_text("places:switch-list")
    wait(lambda: m().get("list") is True)
    cards = sorted(k for k in tg() if k.startswith("places:card:"))
    if check(bool(cards), f"{b} {w}: place cards after List -> Map -> List"):
        s.click_text(cards[0])
        check(wait(lambda: int(snap(s, "home.photos").get("count") or 0) > 0), f"{b} {w}: opening {cards[0]} shows its pictures")
        s.shot(f"c181d-{b}-{w}-3-place")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    widths = [int(x) for x in next((x for x in a[1:] if x[0].isdigit()), "1280,960").split(",")]
    testn, browsers = int(a[0]), ([x for x in a[1:] if not x[0].isdigit()] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            for w in widths:
                run(s, b, w)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181d",
                                shots_to=os.path.expanduser("~/.cache/starbase-shots/" + os.environ.get("SHOTS", "a181d"))))
