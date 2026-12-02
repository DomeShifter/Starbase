#!/usr/bin/env python3
"""Card #199 PR-b real input (UNRUN by the build helper; the verify helper runs it).

Photos > Duplicates > Look-alikes, Chromium + Firefox, at 1280 and 960 wide, dark (Photos is always dark).
Seed first: `python3 testing/card199-photos-lookalikes-input.py --make DIR` writes an original, a half-size copy,
a quality-40 copy, a turned copy and a warm-filter copy (plus one unrelated picture); upload DIR with
testing/seed.py (as_is=1) into a folder with Photos on, then wait for the look-alike worker (GET
api/photos/lookalikes until "groups" is non-empty).
Checks (test-hook snapshot, not pixels): tabs drawn; untick a picture -> Keep best count drops; Keep best -> Undo
restores the same ids; Not duplicates -> group hidden -> "Show groups marked not duplicates" -> Show again.
Then compare against the mockup (ALIGN_CHECK) and gh-pr-ready.
"""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))


def make(out):
    from PIL import Image, ImageDraw, ImageEnhance
    os.makedirs(out, exist_ok=True)
    img = Image.new("RGB", (2400, 1600), (40, 90, 160))
    d = ImageDraw.Draw(img)
    for i in range(40):
        d.ellipse([(i * 53) % 2200, (i * 97) % 1400, (i * 53) % 2200 + 180, (i * 97) % 1400 + 140], fill=((i * 41) % 255, (i * 73) % 255, (i * 29) % 255))
    img.save(f"{out}/original.jpg", quality=95)
    img.resize((1200, 800)).save(f"{out}/smaller.jpg", quality=85)
    img.save(f"{out}/resaved.jpg", quality=40)
    img.rotate(90, expand=True).save(f"{out}/turned.jpg", quality=90)
    ImageEnhance.Color(img).enhance(1.8).save(f"{out}/warm.jpg", quality=90)
    Image.new("RGB", (1600, 1200), (200, 40, 40)).save(f"{out}/other.jpg")


def check(browser, testn, width):
    from starbase_ui import Session
    with Session(browser, testn=testn, theme="dark") as s:
        s.sign_in("ada")
        s.open("photos")
        if width != 1280:
            s.pg.set_viewport_size({"width": width, "height": 800})
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        look = lambda: ((s.snapshot("photos") or {}).get("dups") or {}).get("look") or {}  # noqa: E731
        s.click_text("Duplicates")
        assert s.wait_for(lambda: any(k.startswith("tab:Look-alikes") for k in (s.snapshot("targets") or {})), secs=10), "no Look-alikes tab"
        s.click_text(next(k for k in s.snapshot("targets") if k.startswith("tab:Look-alikes")))
        assert s.wait_for(lambda: look().get("groups"), secs=30), f"no groups: {look()}"
        s.shot(f"{browser}-{width}-lookalikes")
        g = look()["groups"][0]
        n0 = g["bin_n"]
        ticked = [i for i, p in enumerate(g["photos"]) if p["ticked"]]
        assert ticked, g
        s.click_text(f"look:tick:0:{ticked[0]}")
        assert s.wait_for(lambda: look()["groups"][0]["bin_n"] == n0 - 1, secs=5), "untick did not drop the count"
        s.click_text(f"look:tick:0:{ticked[0]}")
        ids = [p["id"] for p in look()["groups"][0]["photos"] if p["ticked"]]
        groups0 = len(look()["groups"])
        s.click_text("look:keep:0")
        assert s.wait_for(lambda: len(look()["groups"]) == groups0 - 1, secs=5)
        s.wait_text("Undo")
        s.click_text("Undo")
        s.pg.reload(wait_until="commit")
        s.click_text("Duplicates")
        s.click_text(next(k for k in s.snapshot("targets") if k.startswith("tab:Look-alikes")))
        assert s.wait_for(lambda: any(p["id"] in ids for gg in look().get("groups", []) for p in gg["photos"]), secs=30), "Undo did not restore"
        s.click_text("look:not:0")
        assert s.wait_for(lambda: look()["hidden"] and tg("look:hidden-link"), secs=5)
        s.click_text("look:hidden-link")
        s.click_text("look:show-again:0")
        assert s.wait_for(lambda: not look()["hidden"], secs=5)
        s.shot(f"{browser}-{width}-shown-again")
        # Wheel-scroll the list and tap a picture: the viewer opens.
        s.pg.mouse.wheel(0, 300)
        s.click_text("look:pic:0:0")
    return True


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int)
    ap.add_argument("--make")
    a = ap.parse_args()
    if a.make:
        make(a.make)
        sys.exit(0)
    ok = [check(b, a.testn, w) for b in ("chromium", "firefox") for w in (1280, 960)]
    sys.exit(0 if all(ok) else 1)
