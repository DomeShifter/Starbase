#!/usr/bin/env python3
"""Photos viewer vs mockup option A (card 127 step 3, PR #349): toolbar order and pitch, the Info panel
(320 px side panel at 1280, a sheet below the photo at 640), sections in order, bin on the bar.
Real input through starbase_ui (targets read from the app's test hook, never guessed). Not run by the builder.
Run: starbase_ui ship_and_run as photos-info-toolbar-input.py does (Chromium and Firefox)."""

import io
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

ORDER = ["When", "Where", "People", "Camera", "File", "Albums", "Tags", "Title and description", "Rights", "Keywords", "Photo ID"]


def run(browser, testn):  # Photos is always dark
    from PIL import Image

    with Session(browser, testn=testn, outdir="shots", theme="dark") as s:
        s.sign_in("ada")
        base, rq = s.base, s.pg.request
        folder = rq.post(f"{base}/api/folders?name=OptA%20{browser}%20{int(time.time())}").json()["path"]
        ids = []
        for n, colour in enumerate(["#3155c0", "#c05531"]):
            buf = io.BytesIO()
            Image.new("RGB", (300 + n, 180), colour).save(buf, "PNG")
            ids.append(rq.post(f"{base}/api/files?folder={quote(folder)}&name=Pic{n}.png&as_is=1", data=buf.getvalue()).json()["id"])
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.click_text("item:Pic0.png")
        s.key("Return")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[0], secs=20)
        for width in (1280, 640):
            s.pg.set_viewport_size({"width": width, "height": 800}); time.sleep(1.5)
            t = s.snapshot("targets")
            names = [k for k in t if k.startswith("viewer:")]
            print(f"BAR {browser} {width}:", sorted(names), flush=True)
            for k in ("viewer:back", "viewer:edit", "viewer:info", "viewer:download", "viewer:more", "viewer:bin"):
                assert k in t, f"{width}: {k} missing (pushed off?)"
            if not s.snapshot("home.photos.viewer.info"):
                s.click_text("viewer:info")
            assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info"), secs=10)
            time.sleep(1)
            v = s.snapshot("home.photos.viewer")
            print(f"INFO {browser} {width}: width={v.get('info_width')} sheet={v.get('info_sheet')} sections={v.get('info_sections')}", flush=True)
            assert v.get("info_sheet") == (width == 640), v.get("info_sheet")
            heads = v.get("info_sections") or []
            assert heads == [h for h in ORDER if h in heads], heads
            s.shot(f"optA-info-{browser}-{width}")
        # Tags: "+ Add tag" opens a box; Enter adds a chip; its x takes it off again.
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        tags = lambda: dict(s.snapshot("home.photos.viewer.info_rows") or []).get("Tags", "")
        s.click_text("viewer:info:add-tag"); time.sleep(0.8)
        s.pg.keyboard.type("harbour"); s.key("Return")
        assert s.wait_for(lambda: tags() == "harbour", secs=10), tags()
        s.shot(f"optA-tag-added-{browser}")
        s.click_text("viewer:info:tag-remove:0")
        assert s.wait_for(lambda: tags() == "", secs=10), tags()
        # Keep working: arrow paging, zoom, bin with undo, close.
        s.key("ArrowRight")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[1], secs=10), "arrow paging"
        s.key("ArrowLeft")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[0], secs=10)
        z = s.snapshot("home.photos.viewer.zoom")
        s.click_text("viewer:zoom-in")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.zoom") > z, secs=5), "zoom"
        s.click_text("viewer:bin")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[1], secs=10), "bin button"
        s.key("Control+z")
        time.sleep(2)
        listed = rq.get(f"{base}/api/files?folder={quote(folder)}").text
        assert "Pic0.png" in listed, "undo brought the binned picture back"
        s.click_text("viewer:back")
        assert s.wait_for(lambda: not s.snapshot("home.photos.viewer"), secs=10), "back arrow closes"
        print(f"PASS {browser}", flush=True)


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--only", default="chromium,firefox")
    a = parser.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/photos-info-option-a", shots_to=str(Path.home() / ".cache/starbase-shots/b349")))
    for b in a.only.split(","):
        run(b, a.testn)
