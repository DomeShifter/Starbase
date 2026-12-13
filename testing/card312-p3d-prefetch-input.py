#!/usr/bin/env python3
"""Card 312 P3.3: scroll a seeded library top to bottom and back: no frame over budget, no grey tiles once the
scroll settles (every tile in view is its preview), and the textures stay bounded (peak printed).

Real input (mouse wheel over the grid), Chromium then Firefox. The run seeds its own twelve pictures taken in
four months of 2001 (far below everything else on the server). Prefetch of the next month's previews and the
drop of far months' textures are covered by the kittests (months_tests.rs); this proves the same flow in a real
browser. A read error = INVALID, never a pass.

Run: SLOT=<slot> SB_CARD=312 starbase-browser-kit run c312p3d testing/card312-p3d-prefetch-input.py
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


def jpeg(colour, taken):
    from PIL import Image

    img = Image.new("RGB", (320, 200), colour)
    exif = Image.Exif()
    exif[0x8769] = {0x9003: taken}  # DateTimeOriginal in the Exif IFD
    buf = io.BytesIO()
    img.save(buf, "JPEG", exif=exif.tobytes())
    return buf.getvalue()


def run(browser):
    wrong = []
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        with U.setup_phase("seed and index the run's pictures"):
            s.sign_in("ada")
            req = s.pg.request
            name = f"C312P3 {browser} {int(time.time())}"
            folder = req.post(f"{s.base}/api/folders?name={quote(name)}").json()["path"]
            ids = []
            pics = [(c, f"2001:{m:02d}:{d:02d} 10:00:00") for m in (1, 2, 3, 4) for c, d in zip(("#c03155", "#3155c0", "#31c055"), (4, 12, 20))]
            for i, (col, taken) in enumerate(pics):
                r = req.post(f"{s.base}/api/files?folder={quote(folder)}&name=c312p3d-{browser}-{i}.jpg&as_is=1", data=jpeg(col, taken))
                ids.append(r.json()["id"])
            assert req.post(f"{s.base}/api/photos/enable?folder={quote(folder)}").ok, "Photos could not be turned on for the run's folder"
            t = time.time()
            while time.time() - t < 120:
                rows = req.get(f"{s.base}/api/photos?folder={quote(folder)}").json().get("photos", [])
                if len(rows) == 12 and all(p.get("state") != "pending" for p in rows):
                    break
                time.sleep(1)
            else:
                raise U.SetupError("the twelve pictures were never read")
        seen, sizes = [], {}

        def on_response(r):
            if "/api/photos?" in r.url:
                u = r.url.split("/api/", 1)[1]
                seen.append(u)
                try:
                    sizes[u] = sizes.get(u, 0) + len(r.body())
                except Exception:
                    pass

        s.pg.on("response", on_response)
        s.open("drive", path="/?test")
        t0 = time.time()
        s.hook("home:photos", on=True)
        drawn = s.wait_for(lambda: ((s.snapshot("home.photos.textures") or {}).get("onscreen") or 0) >= 1, secs=60, every=0.05)
        first_ms = int((time.time() - t0) * 1000)
        s.shot(f"c312p3d-{browser}-opened")
        m = s.snapshot("home.photos.months") or {}
        lib = [u for u in seen if u.startswith("photos?all=1")]
        print(f"MEASURE {browser} first_tiles_ms={first_ms} months={m} library_requests={lib[:6]}", flush=True)
        if not drawn:
            wrong.append(f"{browser}: no tile drawn within 60 s")
        if not m:
            raise U.SetupError("could not read home.photos.months")
        if not lib or not lib[0].startswith("photos?all=1&months=1"):
            wrong.append(f"{browser}: the first library request was not the month counts: {lib[:3]}")
        if not m.get("on"):
            wrong.append(f"{browser}: All photos did not go by months: {m}")
        if m.get("laid", 0) > 3 and m.get("here", 0) >= m.get("laid", 0):
            wrong.append(f"{browser}: every month was loaded at once: {m}")
        # Real wheel down to the bottom of the timeline (where 2001 sits), then back to the top.
        try:
            grid = U.wait_target(s, "photos:grid", 30)
        except Exception as e:
            raise U.SetupError(f"no photos:grid target: {e}")
        x, y = grid[0] + 40, grid[1] + 40  # inside the grid whether the target is a corner or a centre
        s.pg.mouse.move(x, y)
        tex = lambda: s.snapshot("home.photos.textures") or {}
        looks = lambda: (s.snapshot("home.photos") or {}).get("looks") or {}
        over0, peak = tex().get("frames_over_budget", 0), 0

        def wheel_until(delta, done, secs=150):
            nonlocal peak
            t1 = time.time()
            while time.time() - t1 < secs:
                for _ in range(10):
                    s.pg.mouse.wheel(0, delta)
                    time.sleep(0.03)
                peak = max(peak, tex().get("bytes", 0))
                if done():
                    return True
            return False

        def mine():
            return (s.snapshot("home.photos.months") or {}).get("tail_ids") or []

        got = wheel_until(2400, lambda: all(i in mine() for i in ids))
        if not got:
            wrong.append(f"{browser}: wheeling to the bottom never brought the run's twelve pictures")

        def settled():
            lk = looks()
            return bool(lk) and all(v.get("look") == "Preview" for v in lk.values())

        # Settle: no grey (or colour-only) tile may be left in view.
        ok_bottom = s.wait_for(settled, secs=60, every=0.2)
        lk = looks()
        s.shot(f"c312p3d-{browser}-bottom")
        grey = {i: v.get("look") for i, v in lk.items() if v.get("look") != "Preview"}
        print(f"MEASURE {browser} bottom tiles={len(lk)} not_preview={grey} peak_texture_bytes={peak}", flush=True)
        if not lk:
            raise U.SetupError("could not read home.photos.looks")
        if not ok_bottom:
            wrong.append(f"{browser}: tiles still not previews after the scroll settled at the bottom: {grey}")
        # Back to the top: the months above were dropped; their pictures come again.
        wheel_until(-2400, lambda: (s.snapshot("home.photos.textures") or {}).get("onscreen", 0) > 0 and tex().get("count", 0) > 0, secs=60)
        for _ in range(60):
            s.pg.mouse.wheel(0, -4000)
            time.sleep(0.02)
        ok_top = s.wait_for(settled, secs=60, every=0.2)
        lk = looks()
        grey = {i: v.get("look") for i, v in lk.items() if v.get("look") != "Preview"}
        s.shot(f"c312p3d-{browser}-top")
        over1 = tex().get("frames_over_budget", 0)
        full = [u for u in seen if u.startswith("photos?all=1&sort")]
        print(f"MEASURE {browser} top tiles={len(lk)} not_preview={grey} frames_over_budget={over1 - over0} peak_texture_bytes={peak} "
              f"thumb_budget_bytes={tex().get('budget')} full_list_requests={len(full)}", flush=True)
        if not ok_top:
            wrong.append(f"{browser}: tiles still not previews after scrolling back to the top: {grey}")
        if over1 - over0 > 0:
            wrong.append(f"{browser}: {over1 - over0} frames over budget while scrolling")
        if full:
            wrong.append(f"{browser}: the whole list was asked for: {full[:2]}")
        if not wrong:
            print(f"PASS {browser}: scrolled top to bottom and back, every tile in view a preview, no frame over budget", flush=True)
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
