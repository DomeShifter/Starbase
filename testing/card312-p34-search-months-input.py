#!/usr/bin/env python3
"""Card 312 P3.4: in All photos, search, Favourites and Select all never fetch the whole list.

Real input (typing in the search box, Ctrl+A, the Favourites tab), Chromium then Firefox. The run seeds
its own six pictures (two of them starred), then reads the browser's own network log:
  1. typing the run's name in the search box asks `all=1&months=1&...&q=` and the six pictures show;
  2. Ctrl+A selects all six (ids from the server, `all=1&ids=1`);
  3. the Favourites tab asks `all=1&...&fav=1` and shows the starred pictures (at least the run's two);
  4. a request for the whole list (`photos?all=1&sort=` without fav) is never made while doing 1-3.
A read error = INVALID, never a pass.

Run: SLOT=<slot> SB_CARD=312 starbase-browser-kit run c312p34 testing/card312-p34-search-months-input.py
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
    exif[0x8769] = {0x9003: taken}
    buf = io.BytesIO()
    img.save(buf, "JPEG", exif=exif.tobytes())
    return buf.getvalue()


def run(browser):
    wrong = []
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        with U.setup_phase("seed and index the run's pictures"):
            s.sign_in("ada")
            req = s.pg.request
            tag = f"c312p34{browser}{int(time.time())}"
            folder = req.post(f"{s.base}/api/folders?name={quote(tag)}").json()["path"]
            ids = []
            for i, (col, taken) in enumerate([("#c03155", "2001:03:04 10:00:00"), ("#3155c0", "2001:03:20 10:00:00"), ("#31c055", "2001:03:28 23:59:59"),
                                              ("#c0a031", "2001:04:01 00:00:00"), ("#a031c0", "2001:04:10 10:00:00"), ("#31a0c0", "2001:04:29 10:00:00")]):
                r = req.post(f"{s.base}/api/files?folder={quote(folder)}&name={tag}-{i}.jpg&as_is=1", data=jpeg(col, taken))
                ids.append(r.json()["id"])
            for i in ids[:2]:
                assert req.post(f"{s.base}/api/files/{i}/star", data='{"on":true}', headers={"content-type": "application/json"}).ok, "star failed"
            assert req.post(f"{s.base}/api/photos/enable?folder={quote(folder)}").ok, "Photos could not be turned on for the run's folder"
            t = time.time()
            while time.time() - t < 120:
                rows = req.get(f"{s.base}/api/photos?folder={quote(folder)}").json().get("photos", [])
                if len(rows) == 6 and all(p.get("state") != "pending" for p in rows):
                    break
                time.sleep(1)
            else:
                raise U.SetupError("the six pictures were never read")
        seen = []
        s.pg.on("response", lambda r: seen.append(r.url.split("/api/", 1)[1]) if "/api/photos?" in r.url else None)
        s.open("drive", path="/?test")
        s.hook("home:photos", on=True)
        if not s.wait_for(lambda: ((s.snapshot("home.photos.months") or {}).get("on")), secs=60, every=0.2):
            raise U.SetupError("All photos never went by months")
        # 1. search
        s.scroll_to("photo-search"); s.click_text("photo-search")
        s.pg.keyboard.type(tag, delay=40)
        got = s.wait_for(lambda: (s.snapshot("home.photos.months") or {}).get("total") == 6, secs=60, every=0.3)
        m = s.snapshot("home.photos.months") or {}
        s.shot(f"c312p34-{browser}-search")
        asked = [u for u in seen if "&q=" in u]
        print(f"MEASURE {browser} search months={m} requests_with_q={asked[:4]}", flush=True)
        if not got:
            wrong.append(f"{browser}: search did not narrow the months to the run's six pictures: {m}")
        if not any(u.startswith("photos?all=1&months=1") for u in asked):
            wrong.append(f"{browser}: the search did not ask the months with its words: {asked[:3]}")
        # 2. Select all
        # The search box still has the keyboard (Ctrl+A would select its text): Escape hands it back to the grid.
        s.key("Escape", settle=0.8)
        q_after = (s.snapshot("home.photos.months") or {}).get("q")
        if q_after != m.get("q"):
            raise U.SetupError(f"Escape changed the search ({m.get('q')!r} -> {q_after!r}); cannot reach the grid with the keyboard")
        s.pg.mouse.move(400, 400)
        s.key("Control+a", settle=1.5)
        sel = (s.snapshot("home.photos.library") or {}).get("selected")
        print(f"MEASURE {browser} selected_after_ctrl_a={sel} ids_requests={[u for u in seen if 'ids=1' in u]}", flush=True)
        if sel != 6:
            wrong.append(f"{browser}: Select all selected {sel}, not the six")
        if not any("ids=1" in u for u in seen):
            wrong.append(f"{browser}: Select all did not ask for ids")
        # 3. Favourites (the search is cleared first)
        s.scroll_to("photo-search"); s.click_text("photo-search")
        s.key("Control+a")
        s.key("BackSpace", settle=1.0)
        s.hook("home:photos:tab", tab="favourites")
        fav_ok = s.wait_for(lambda: any("fav=1" in u for u in seen) and ((s.snapshot("home.photos.favourites") or {}).get("shown") or 0) >= 2, secs=60, every=0.3)
        fav = s.snapshot("home.photos.favourites") or {}
        s.shot(f"c312p34-{browser}-favourites")
        print(f"MEASURE {browser} favourites={fav} fav_requests={[u for u in seen if 'fav=1' in u]}", flush=True)
        if not fav_ok:
            wrong.append(f"{browser}: Favourites did not show the two starred pictures: {fav}")
        full = [u for u in seen if u.startswith("photos?all=1&sort") and "fav=1" not in u]
        if full:
            wrong.append(f"{browser}: the whole list was asked for: {full[:2]}")
        if not wrong:
            print(f"PASS {browser}: search by months, Select all by ids, Favourites narrowed, 0 whole-list fetches", flush=True)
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
