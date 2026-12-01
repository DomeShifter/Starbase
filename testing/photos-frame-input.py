#!/usr/bin/env python3
"""Card 127 step 1 (Photos shared frame): top bar, grid ⋮ menu, Scan now in Settings, empty pages.

Written by the build helper, NOT RUN yet: the verify helper runs and fixes it.
Usage: testing/photos-frame-input.py --testn N   (Chromium + Firefox)
"""
import argparse
from pathlib import Path
import sys
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def enter_photos(s):
    s.open("drive")
    s.hook("home:folder", path="ada/seed-gps")
    s.pg.wait_for_timeout(2000)
    s.hook("home:photos", on=True)
    s.pg.wait_for_timeout(2500)
    s.hook("home:photos:enable")
    s.pg.wait_for_timeout(5000)
    s.hook("home:photos:tab", tab="photos")
    s.pg.wait_for_timeout(3000)


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        enter_photos(s)
        t = lambda: s.snapshot("targets")
        # 1. Top bar: Upload + account only; no View / Scan now / Slideshow / Return to Drive.
        assert s.wait_text("photos:upload")
        gone = [k for k in ("photo-exit", "photos:view-menu", "photos:scan-now", "photo-menu") if k in t()]
        assert not gone, f"still in the top bar: {gone}"
        up, acct = t()["photos:upload"], t()["account:avatar"]
        assert up[0] < acct[0], (up, acct)
        # 2. Grid ⋮ menu: View options + Slideshow.
        s.pg.mouse.click(*t()["photos:more"])
        assert s.wait_text("photos:view:show") and (s.snapshot("home.photos") or {})["moreOpen"] is True
        s.pg.keyboard.press("Escape")
        # 3. Empty pages: Albums empty (New album button) / People off wording.
        s.pg.mouse.click(*t()["Albums"])
        assert s.wait_text("photos:page-title")
        if "empty:albums" in t():
            assert "empty:albums:main" in t(), "Albums empty page has its New album button"
        # 3b. Title rows (card 127 D): 22 px title at the left, actions at the right end.
        title = t()["albums:title"]
        assert (s.snapshot("home.photos") or {})["pageTitle"] == "Albums"
        if "pill-New album" in t():
            new = t()["pill-New album"]
            assert new[0] > title[0] + 300, f"New album is not at the right of the title row: {new} vs {title}"
        for side, key, word in (("People", "people:title", "People"), ("Places", "places:title", "Places"),
                                ("Moments", "moments:title", "Moments"), ("Duplicates", "dups:title", "Duplicates")):
            if side in t():
                s.pg.mouse.click(*t()[side])
                assert s.wait_text(key), f"{word}: no title row"
                assert (s.snapshot("home.photos") or {})["pageTitle"] == word
                assert abs(t()[key][1] - title[1]) < 2 and abs(t()[key][0] - title[0]) < 40, f"{word} title not at the content edge: {t()[key]} vs {title}"
        # 4. Search with no hits -> shared "No matches" page.
        s.pg.mouse.click(*t()["Photos"])
        s.pg.mouse.click(*t()["photo-search"])
        s.pg.keyboard.type("zzqqxx-no-such-photo")
        assert s.wait_text("empty:no-matches")
        s.pg.keyboard.press("Control+A")
        s.pg.keyboard.press("Backspace")
        # 5. Scan now lives in Settings > Photos.
        s.click_text("account:avatar", button=3)
        s.click_text("tab:Photos")
        assert s.wait_text("settings:photos-scan-now")
        s.pg.mouse.click(*t()["settings:photos-scan-now"])
        assert s.wait_text("photos:scan-status")
        s.pg.keyboard.press("Escape")
        # 5b. The Settings scan works WITHOUT Photos open in the tab (Settings calls the server).
        s.open("drive")
        s.click_text("account:avatar", button=3)
        s.click_text("tab:Photos")
        assert s.wait_text("settings:photos-scan-now")
        s.pg.mouse.click(*t()["settings:photos-scan-now"])
        for _ in range(120):
            said = (s.snapshot("account").get("photosScan") or {}).get("said", "")
            if said.startswith(("No new photos", "Up to date", "A scan was started")):
                break
            s.pg.wait_for_timeout(500)
        else:
            raise AssertionError(f"scan from Drive never finished: {said!r}")
        s.pg.keyboard.press("Escape")
        enter_photos(s)
        # 6. Drive logo top left returns to Drive.
        s.click_text("bar:logo"); s.pg.wait_for_timeout(1000); s.click_text("bar:app:drive")
        assert s.wait_text("drive:photo_mode") or "photos:upload" not in t(), "Drive logo did not return to Drive"
        # 7. Smoke: click into the grid, type, wheel-scroll; each must take effect.
        enter_photos(s)
        tile = lambda: t().get("photos:tile:0")
        y0 = tile()[1] if tile() else None
        s.pg.mouse.move(700, 500)
        s.pg.mouse.wheel(0, 2500)
        s.pg.wait_for_timeout(1500)
        y1 = tile()[1] if tile() else None
        assert y0 != y1, f"smoke: wheel did not scroll the grid ({y0} -> {y1})"
        s.pg.mouse.wheel(0, -9000)
        s.pg.wait_for_timeout(1000)
        s.pg.mouse.click(*t()["photo-search"])
        s.pg.keyboard.type("abc")
        s.pg.wait_for_timeout(800)
        s.pg.keyboard.press("Control+A")
        s.pg.keyboard.press("Backspace")
        assert s.wait_text("photos:tile:0"), "smoke: grid tiles gone after clearing search"
        s.pg.mouse.click(*t()["photos:tile:0"])
        s.pg.wait_for_timeout(1500)
        s.pg.keyboard.press("Escape")
        print(f"PASS {browser}: Photos frame (top bar, ⋮ menu, empty pages, Scan in Settings, Drive logo)", flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--testn", type=int, required=True)
    p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-frame-input", env="set -o pipefail &&"))
    for browser in ("chromium", "firefox"):
        check(browser, a.testn)
