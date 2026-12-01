#!/usr/bin/env python3
"""Screenshots of the open photo with Info open at 1280 and 640, to put beside the card-info mockups.
Run: photos-info-mockup-shots.py --testn N [--only chromium]. Shots: ~/.cache/starbase-shots/info-mock."""
import argparse, io, sys, time
from pathlib import Path
from urllib.parse import quote
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def run(browser, testn):
    from PIL import Image
    with Session(browser, testn=testn, outdir="shots", theme="dark") as s:
        s.sign_in("ada")
        base, rq = s.base, s.pg.request
        folder = rq.post(f"{base}/api/folders?name=Mock%20{browser}").json()["path"]
        buf = io.BytesIO(); Image.new("RGB", (900, 600), "#3155c0").save(buf, "PNG")
        fid = rq.post(f"{base}/api/files?folder={quote(folder)}&name=Landscape.png&as_is=1", data=buf.getvalue()).json()["id"]
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.click_text("item:Landscape.png"); s.key("Return")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == fid, secs=20)
        s.click_text("viewer:info")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info"), secs=10)
        for w in (1280, 640):
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)
            t = s.snapshot("targets") or {}
            print(browser, w, sorted((k, v[0]) for k, v in t.items() if k.startswith("viewer:") and k.count(":") == 1), flush=True)
            s.shot(f"mock-{browser}-{w}")


if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("--testn", type=int, required=True); p.add_argument("--remote", action="store_true"); p.add_argument("--only", default="chromium,firefox")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/photos-info-mock", shots_to=str(Path.home() / ".cache/starbase-shots/info-mock")))
    for b in a.only.split(","): run(b, a.testn)
