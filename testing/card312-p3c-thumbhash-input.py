#!/usr/bin/env python3
"""Card 312 P3.2: colour tiles (ThumbHash) while previews are slow.

Chromium then Firefox. The run seeds its own four pictures (strong colours, two wide, two tall, no
EXIF date so they sort newest), waits until the server lists each with a `th`, then holds EVERY
preview request (api/photos/thumb/...) and opens Photos > All photos. Checked:
  1. with previews held, each of the run's tiles shows its colours (app hook: look = Colour), and
     the screenshot's pixel at the tile's centre is coloured, not the grey loading tile;
  2. the previews are let go: each tile turns to the preview (look = Preview) in the SAME rect
     (no layout jump on the swap).
A read error = INVALID, never a pass.

Run: SLOT=<slot> SB_CARD=312 starbase-browser-kit run c312p3c testing/card312-p3c-thumbhash-input.py
"""
import io
import os
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}

PICS = [((480, 240), "#d02020"), ((240, 480), "#2040d0"), ((480, 240), "#20b040"), ((240, 480), "#d0a020")]


def jpeg(size, colour):
    from PIL import Image

    img = Image.new("RGB", size, colour)
    buf = io.BytesIO()
    img.save(buf, "JPEG")
    return buf.getvalue()


def run(browser):
    wrong = []
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        with U.setup_phase("seed and index the run's pictures"):
            s.sign_in("ada")
            req = s.pg.request
            name = f"C312P3C {browser} {int(time.time())}"
            folder = req.post(f"{s.base}/api/folders?name={quote(name)}").json()["path"]
            ids = []
            for i, (size, col) in enumerate(PICS):
                r = req.post(f"{s.base}/api/files?folder={quote(folder)}&name=c312p3c-{browser}-{i}.jpg&as_is=1", data=jpeg(size, col))
                ids.append(r.json()["id"])
            assert req.post(f"{s.base}/api/photos/enable?folder={quote(folder)}").ok, "Photos could not be turned on for the run's folder"
            t = time.time()
            while time.time() - t < 120:
                rows = req.get(f"{s.base}/api/photos?folder={quote(folder)}").json().get("photos", [])
                if len(rows) == 4 and all(p.get("state") == "ready" and p.get("th") for p in rows):
                    break
                time.sleep(1)
            else:
                raise U.SetupError(f"the four pictures never listed with a th: {rows}")
        held = []

        def hold(route):
            held.append(route.continue_)

        s.pg.route("**/api/photos/thumb/**", hold)
        s.open("drive", path="/?test")
        s.hook("home:photos", on=True)

        def looks():
            return (s.snapshot("home.photos") or {}).get("looks") or {}

        def ours(want):
            lk = looks()
            return all((lk.get(i) or {}).get("look") == want for i in ids)

        colour = s.wait_for(lambda: ours("Colour"), secs=60, every=0.1)
        lk = looks()
        if not lk:
            s.shot(f"c312p3c-{browser}-no-looks")
            ph = s.snapshot("home.photos") or {}
            print(f"DIAG {browser} keys={sorted(ph)[:80]} textures={ph.get('textures')} items={len(ph.get('items') or [])} looks={ph.get('looks')!r}", flush=True)
            raise U.SetupError("could not read home.photos.looks")
        before = {i: (lk.get(i) or {}).get("rect") for i in ids}
        shot = s.shot(f"c312p3c-{browser}-held")
        print(f"MEASURE {browser} held={len(held)} looks_held={ {i: (lk.get(i) or {}).get('look') for i in ids} }", flush=True)
        if not colour:
            wrong.append(f"{browser}: with previews held, the run's tiles were not all colour tiles: { {i: lk.get(i) for i in ids} }")
        else:
            # The screenshot's pixel at each tile's centre: coloured (the seed's hue), not grey.
            from PIL import Image

            img = Image.open(shot).convert("RGB")
            dpr = s.pg.evaluate("window.devicePixelRatio") or 1
            for i, (_, col) in zip(ids, PICS):
                x, y, w, h = before[i]
                px = img.getpixel((int((x + w / 2) * dpr), int((y + h / 2) * dpr)))
                want = tuple(int(col[k:k + 2], 16) for k in (1, 3, 5))
                spread = max(px) - min(px)
                print(f"MEASURE {browser} tile {i} centre={px} seed={want} spread={spread}", flush=True)
                if spread < 60 or px.index(max(px)) != want.index(max(want)):
                    wrong.append(f"{browser}: tile {i} centre {px} is not the picture's colour {want} (grey or wrong)")
        # Let the previews go; each tile swaps to its preview in the same rect.
        s.pg.unroute("**/api/photos/thumb/**")
        for go in held:
            try:
                go()
            except Exception as ex:
                if "already handled" not in str(ex):
                    raise
        preview = s.wait_for(lambda: ours("Preview"), secs=60, every=0.1)
        lk = looks()
        after = {i: (lk.get(i) or {}).get("rect") for i in ids}
        s.shot(f"c312p3c-{browser}-previews")
        print(f"MEASURE {browser} rects_before={before} rects_after={after}", flush=True)
        if not preview:
            wrong.append(f"{browser}: the previews never replaced the colour tiles: { {i: lk.get(i) for i in ids} }")
        jumped = [i for i in ids if not before[i] or not after[i] or any(abs(a - b) > 0.5 for a, b in zip(before[i], after[i]))]
        if jumped:
            wrong.append(f"{browser}: tiles moved or resized on the swap: { {i: (before[i], after[i]) for i in jumped} }")
        if not wrong:
            print(f"PASS {browser}: colour tiles while previews were held, previews swapped in with no layout jump", flush=True)
    return wrong


def main():
    browsers = [os.environ["SBK_BROWSER"]] if os.environ.get("SBK_BROWSER") else ["chromium", "firefox"]
    wrong = []
    for b in browsers:
        wrong += run(b)
    for w in wrong:
        print(f"FAIL {w}", flush=True)
    if wrong:
        sys.exit(1)
    print("PASS all", flush=True)


if __name__ == "__main__":
    main()
