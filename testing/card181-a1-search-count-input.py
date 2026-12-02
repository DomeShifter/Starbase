#!/usr/bin/env python3
"""Real-input check of card 181 PR A1 (rows 1, 1b, 5, 13), Chromium + Firefox, 1280 and 960 wide (Photos is always dark).
Run:  python3 testing/card181-a1-search-count-input.py <TESTN> [chromium|firefox]
(ships itself to CT105 with starbase_ui.ship_and_run.) Test data: ada's library seeded with pictures whose names hold
"aldrin" (3 of them; the verify helper seeds them, e.g. seed.py with names containing aldrin) among many others.
Per browser and width:
 1. Library (All photos): `photos:menu:folders` IS in targets (FAIL if absent). Count line (home.photos.countLines[0])
    equals "<count> pictures" where count = home.photos.count (tiles listed).
 2. Search box alignment (row 13): left of `photo-search` (centre - width/2 from target_sizes) equals the content
    panel's left edge (300 at 1280, 260 at 960), within 2 px. Compare a shot with mockup frame F5.
 3. Type "aldrin": count line says "3 pictures", tiles = 3, `photos:menu:folders` gone.
 3b. (design fix) Search results sit under day headings: home.photos.library.dated is true and
    library.headings is non-empty. The count line's centre y (`photos:scope:count`) equals Slideshow's
    (`photos:slideshow`) within 1 px, in the library and in the search. `photo-search:clear` (the X) is shown.
 4. Clear the search with the X (`photo-search:clear`): the box is empty, the old count is back and
    `photos:menu:folders` is back; the X is gone.
 5. Bin (1280 only): select 2 pictures (photos:tile:0, ctrl photos:tile:1), Delete key: note says
    "2 pictures moved to the Bin" with Undo, count line drops by 2; then 1 picture: "Moved to the Bin", drops by 1.
Shots: c181a1-<browser>-<w>-*.png. Exit 1 on any FAIL; missing data FAILS (never a silent pass)."""
import os, sys, time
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


def ph(s):
    return snap(s, "home.photos")


def line(s):
    cl = ph(s).get("countLines") or []
    return cl[0] if cl else ""


def plural(n):
    return "1 picture" if n == 1 else f"{n} pictures"


def note(s):
    # The Bin note is Drive's shared note (home.note), the same one Drive shows.
    n = snap(s, "home").get("note")
    return (n.get("text") if isinstance(n, dict) else n) or ""


def tick(s, i):
    """Click picture i's tick box (pick::box_rect: 28 px square centred 16,16 from the tile's top-left), measured
    from the tile's hook rect, so the click selects instead of opening the viewer."""
    t = snap(s, "targets").get(f"photos:tile:{i}"); z = snap(s, "target_sizes").get(f"photos:tile:{i}")
    if not check(bool(t) and bool(z), f"tile {i} rect for the tick box"):
        return
    s.click_xy(float(t[0]) - float(z[0]) / 2 + 16, float(t[1]) - float(z[1]) / 2 + 16); time.sleep(0.6)


def open_photos(s):
    # A fresh Drive page switched to Photos through the test hook (starbase_ui has no "photos" app URL).
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2)


def level(s, what):
    """Row fix: the count line's centre is level with Slideshow's (within 1 px)."""
    t = snap(s, "targets"); c, sl = t.get("photos:scope:count"), t.get("photos:slideshow")
    if check(bool(c) and bool(sl), f"{what}: count line + Slideshow targets present"):
        check(abs(float(c[1]) - float(sl[1])) <= 1.0, f"{what}: count centre y {float(c[1]):.1f} == Slideshow {float(sl[1]):.1f}")


def run(s, b, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    open_photos(s)
    check(bool(s.wait_for(lambda: "photos:tile:0" in snap(s, "targets"), secs=40)), f"{b} {w}: library listed")
    t = snap(s, "targets")
    check("photos:menu:folders" in t, f"{b} {w}: folder switch shown before the search")
    full = ph(s).get("count") or 0
    check(full > 3 and line(s) == plural(full), f"{b} {w}: count line {line(s)!r} == tiles {full}")
    sz = snap(s, "target_sizes").get("photo-search")
    if check(bool(sz) and "photo-search" in t, f"{b} {w}: search box target present"):
        left = float(t["photo-search"][0]) - float(sz[0]) / 2
        edge = 300.0 if w >= 1100 else 260.0  # foldertree::left_width (HEAD_ONE_ROW)
        check(abs(left - edge) <= 2, f"{b} {w}: search box left {left:.1f} at panel edge {edge}")
    level(s, f"{b} {w} library")
    s.shot(f"c181a1-{b}-{w}-library")
    s.click_text("photo-search"); s.pg.keyboard.type("aldrin", delay=40); time.sleep(2)
    p = ph(s); t = snap(s, "targets")
    check(p.get("count") == 3 and line(s) == "3 pictures", f"{b} {w}: search aldrin -> {line(s)!r}, tiles {p.get('count')}")
    check("photos:menu:folders" not in t, f"{b} {w}: folder switch hidden while searching")
    lib = p.get("library") or {}
    check(lib.get("dated") is True and bool(lib.get("headings")), f"{b} {w}: search results under day headings {lib.get('headings')}")
    level(s, f"{b} {w} search")
    check("photo-search:clear" in t, f"{b} {w}: clear X shown in the search box")
    s.shot(f"c181a1-{b}-{w}-search")
    s.click_text("photo-search:clear"); time.sleep(1.5)
    check(not (ph(s).get("query") or ""), f"{b} {w}: X emptied the search ({ph(s).get('query')!r})")
    check("photo-search:clear" not in snap(s, "targets"), f"{b} {w}: X gone once empty")
    check(line(s) == plural(full), f"{b} {w}: cleared -> {line(s)!r}")
    check("photos:menu:folders" in snap(s, "targets"), f"{b} {w}: folder switch back after clearing")
    if w != 1280:
        return
    # Smoke: wheel-scroll the grid (picture changes), then back; click + type was the search above.
    t = snap(s, "targets"); tile = t.get("photos:tile:0")
    if check(tile is not None, f"{b} smoke: a tile to scroll"):
        before = s.pg.screenshot()
        s.pg.mouse.move(float(tile[0]), float(tile[1])); s.pg.mouse.wheel(0, 900); time.sleep(1)
        check(s.pg.screenshot() != before, f"{b} smoke: wheel scrolls the grid")
        s.pg.mouse.wheel(0, -3000); time.sleep(0.8)
    tick(s, 0); tick(s, 1); s.key("Delete"); time.sleep(1.5)
    check(note(s) == "2 pictures moved to the Bin", f"{b}: note {note(s)!r}")
    check(line(s) == plural(full - 2), f"{b}: after 2 to the Bin -> {line(s)!r}")
    s.shot(f"c181a1-{b}-bin2")
    tick(s, 0); s.key("Delete"); time.sleep(1.5)
    check(note(s) == "Moved to the Bin", f"{b}: note {note(s)!r}")
    check(line(s) == plural(full - 3), f"{b}: after 1 more -> {line(s)!r}")
    s.pg.keyboard.press("Control+z"); time.sleep(2)
    s.pg.keyboard.press("Control+z"); time.sleep(3)


def narrow(s, b):
    """640 wide: shots for the mockup side-by-side, plus the search count (no panel-edge check: the menu folds away)."""
    s.pg.set_viewport_size({"width": 640, "height": 800})
    open_photos(s)
    check(bool(s.wait_for(lambda: "photos:tile:0" in snap(s, "targets"), secs=40)), f"{b} 640: library listed")
    s.shot(f"c181a1-{b}-640-library")
    s.click_text("photo-search"); s.pg.keyboard.type("aldrin", delay=40); time.sleep(2)
    check(ph(s).get("count") == 3 and line(s) == "3 pictures", f"{b} 640: search aldrin -> {line(s)!r}")
    s.shot(f"c181a1-{b}-640-search")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            for w in (1280, 960):
                run(s, b, w)
            narrow(s, b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181a1", shots_to=os.path.expanduser("~/.cache/starbase-shots/a181")))
