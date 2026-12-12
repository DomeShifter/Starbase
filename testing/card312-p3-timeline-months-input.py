#!/usr/bin/env python3
"""Card 312 P3 slice 1: Photos > All photos goes by months.

Real input (mouse wheel over the grid), Chromium then Firefox. The run seeds its own six pictures
taken in two months of 2001 (far below everything else on the server), then opens All photos and
checks, from the browser's own network log and the app's test hook:
  1. the first library request is the month counts (`all=1&months=1`), and the whole list
     (`all=1&sort=`) is never asked for;
  2. the first tiles are drawn (time from opening Photos is printed: first_tiles_ms), and only a
     few months are here (months.here < months.laid when there are more than 3 months);
  3. wheeling down to the bottom asks for the 2001 months and the run's six pictures arrive;
  4. frames over budget while wheeling (frames_over_budget) and the bytes of every api/photos
     reply are printed (MEASURE lines).
A read error = INVALID, never a pass.

Run: SLOT=<slot> SB_CARD=312 starbase-browser-kit run c312p3 testing/card312-p3-timeline-months-input.py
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
            for i, (col, taken) in enumerate([("#c03155", "2001:03:04 10:00:00"), ("#3155c0", "2001:03:20 10:00:00"), ("#31c055", "2001:03:28 23:59:59"),
                                              ("#c0a031", "2001:04:01 00:00:00"), ("#a031c0", "2001:04:10 10:00:00"), ("#31a0c0", "2001:04:29 10:00:00")]):
                r = req.post(f"{s.base}/api/files?folder={quote(folder)}&name=c312p3-{browser}-{i}.jpg&as_is=1", data=jpeg(col, taken))
                ids.append(r.json()["id"])
            assert req.post(f"{s.base}/api/photos/enable?folder={quote(folder)}").ok, "Photos could not be turned on for the run's folder"
            t = time.time()
            while time.time() - t < 120:
                rows = req.get(f"{s.base}/api/photos?folder={quote(folder)}").json().get("photos", [])
                if len(rows) == 6 and all(p.get("state") != "pending" for p in rows):
                    break
                time.sleep(1)
            else:
                raise U.SetupError("the six pictures were never read")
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
        s.shot(f"c312p3-{browser}-opened")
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
        # Real wheel down to the bottom of the timeline, where 2001 sits.
        try:
            grid = U.wait_target(s, "photos:grid", 30)
        except Exception as e:
            raise U.SetupError(f"no photos:grid target: {e}")
        x, y = grid[0] + 40, grid[1] + 40  # inside the grid whether the target is a corner or a centre
        s.pg.mouse.move(x, y)
        over0 = (s.snapshot("home.photos.textures") or {}).get("frames_over_budget", 0)
        t1 = time.time()
        got = False
        while time.time() - t1 < 150:
            for _ in range(10):
                s.pg.mouse.wheel(0, 2400)
                time.sleep(0.03)
            ids_here = (s.snapshot("home.photos.months") or {}).get("tail_ids") or []
            asked = [u for u in seen if "month=2001-0" in u]
            if len(asked) >= 2 and all(i in ids_here for i in ids):
                got = True
                break
        over1 = (s.snapshot("home.photos.textures") or {}).get("frames_over_budget", 0)
        s.shot(f"c312p3-{browser}-bottom")
        total_bytes = sum(sizes.values())
        full = [u for u in seen if u.startswith("photos?all=1&sort")]
        print(f"MEASURE {browser} wheel_to_bottom_s={time.time() - t1:.1f} frames_over_budget={over1 - over0} api_photos_bytes={total_bytes} "
              f"month_requests={len([u for u in seen if '&month=' in u])} full_list_requests={len(full)} months_after={s.snapshot('home.photos.months')}", flush=True)
        if not got:
            wrong.append(f"{browser}: wheeling to the bottom never brought the 2001 months and the run's six pictures (asked: {[u for u in seen if 'month=2001' in u]})")
        if full:
            wrong.append(f"{browser}: the whole list was asked for: {full[:2]}")
        if not wrong:
            print(f"PASS {browser}: months first, 2001 months loaded on scroll, six pictures here", flush=True)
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
