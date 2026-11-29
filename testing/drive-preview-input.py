#!/usr/bin/env python3
"""Drive preview: small picture opens at 100% (not scaled up); card thumbnail is corner-clipped."""

import argparse
import io
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def run(browser, testn):
    from PIL import Image

    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        base = s.base
        requests = s.pg.request
        folder = requests.post(f"{base}/api/folders?name=Preview%20{browser}").json()["path"]
        ids = {}
        for name, size in (("Small.png", (200, 120)), ("Big.png", (3000, 2000))):
            buf = io.BytesIO()
            Image.new("RGB", size, "#3155c0").save(buf, "PNG")
            ids[name] = requests.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=buf.getvalue()).json()["id"]
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.wait_text("item:Small.png")
        s.shot("grid-" + browser)  # look: thumbnails stay inside the rounded corners
        scale = lambda: s.snapshot("home.photos.viewer.scale")
        def check(phase):
            for name, small in (("Small.png", True), ("Big.png", False)):
                if phase == "drive":
                    s.click_text("item:" + name)
                    s.key("Return")
                else:  # Photos grid: open the tile whose id is this file's
                    for i in range(2):
                        s.click_text(f"photos:tile:{i}")
                        s.wait_for(lambda: scale() is not None, secs=10)
                        if s.snapshot("home.photos.viewer.id") == ids[name]:
                            break
                        s.key("Escape")
                assert s.wait_for(lambda: scale() is not None, secs=20), "viewer did not open " + name
                s.wait_for(lambda: s.snapshot("home.photos.viewer.showing") not in (None, "none"), secs=15)
                time.sleep(1.5)
                v = scale()
                ok = (abs(v - 1.0) < 0.01) if small else (v < 1.0)
                print(browser, phase, name, "scale", v, "showing", s.snapshot("home.photos.viewer.showing"), "OK" if ok else "BAD", flush=True)
                if not ok and phase == "photos":
                    raise AssertionError(f"{name}: bad scale {v}")
                s.shot(f"viewer-{phase}-" + name[:-4].lower() + "-" + browser)
                s.click_text("viewer:zoom_in")
                assert s.wait_for(lambda: scale() > v * 1.2, secs=5), "zoom in did nothing"
                s.click_text("viewer:zoom_out")
                assert s.wait_for(lambda: abs(scale() - v) < 0.01, secs=5), "zoom out did not return"
                s.key("Escape")
                assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10)

        check("drive")  # unindexed folder: the listing has no picture size yet
        s.hook("home:photos", on=True)
        time.sleep(2)
        s.hook("home:photos:enable")
        time.sleep(6)
        assert s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= 2, secs=90), "photos not indexed"
        check("photos")
        print(f"PASS {browser}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/dpv-drive-preview", shots_to=str(Path.home() / ".cache/starbase-shots/dpv")))
    for browser in ("chromium", "firefox"):
        run(browser, args.testn)
