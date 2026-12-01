#!/usr/bin/env python3
"""Card #79: the "+" in Drive's "+ New" button has the same colour as the word "New", light and dark.
Real input on a CT105 test server, Chromium + Firefox (needs Pillow). Samples the screenshot: in the pill, the pixel
furthest from the pill fill inside the icon area (left) vs inside the label area (right); the two must match within 24 levels.
Shots in ~/.cache/starbase-shots/pl79 for the look. Each theme's New pill is also shot zoomed (clip x2 not needed)."""

import argparse, io
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def far(img, box, bg):
    best, d = None, -1
    for y in range(box[1], box[3]):
        for x in range(box[0], box[2]):
            p = img.getpixel((x, y))[:3]
            dist = sum(abs(a - b) for a, b in zip(p, bg))
            if dist > d:
                best, d = p, dist
    return best


def check(browser, testn, theme, view):
    from PIL import Image
    with Session(browser, testn=testn, theme=theme) as s:
        s.sign_in()
        s.open("drive")
        # Drive's own look (localStorage); Photo Mode is always dark by design (no Light theme row), so the Photos
        # check runs on the Photos tab's New pill, which follows the Drive look.
        s.pg.evaluate(f"localStorage.setItem('starbase_drive_dark', '{'1' if theme == 'dark' else '0'}')")
        if view == "drive":
            s.open("drive")
            assert s.wait_text("New")
            target = "New"
        else:
            s.open("drive", tab="photos")
            target = "photos:new"
            assert s.wait_for(lambda: target in (s.snapshot().get("targets") or {}))
        time.sleep(1)
        t = s.snapshot("targets")
        cx, cy = t[target][0], t[target][1]
        img = Image.open(io.BytesIO(s.pg.screenshot())).convert("RGB")
        dpr = img.width / s.pg.evaluate("innerWidth")
        cx, cy = cx * dpr, cy * dpr
        # The pill is ~44 px tall; the icon is 24 px at the left padding, the word sits right of it.
        bg = img.getpixel((int(cx - 38 * dpr), int(cy)))
        icon = far(img, (int(cx - 28 * dpr), int(cy - 8 * dpr), int(cx - 6 * dpr), int(cy + 8 * dpr)), bg)
        word = far(img, (int(cx + 2 * dpr), int(cy - 8 * dpr), int(cx + 28 * dpr), int(cy + 8 * dpr)), bg)
        s.pg.screenshot(path=f"{s.outdir}/{browser}-{view}-{theme}-new-pill.png",
                        clip={"x": max(cx / dpr - 60, 0), "y": max(cy / dpr - 30, 0), "width": 140, "height": 60})
        print(f"{browser} {view} {theme}: fill={bg} plus={icon} label={word}", flush=True)
        assert max(abs(a - b) for a, b in zip(icon, word)) <= 24, f"+ {icon} differs from label {word}"
        print(f"PASS {browser} {view} {theme}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/new-plus-colour-input",
                              shots_to=str(Path.home() / ".cache/starbase-shots/pl79")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        for view in ("drive", "photos"):
            for theme in ("light", "dark"):
                check(browser, args.testn, theme, view)
