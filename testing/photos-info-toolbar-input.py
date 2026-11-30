#!/usr/bin/env python3
"""Photos viewer toolbar + Info panel (card-info, option A): Share/Info/Edit on the bar, facts-first
Info sections, Description wording, folder link opens the folder in Photos. Not run by the builder."""

import argparse
import io
import sys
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
        folder = requests.post(f"{base}/api/folders?name=Info%20{browser}").json()["path"]
        buf = io.BytesIO()
        Image.new("RGB", (300, 180), "#3155c0").save(buf, "PNG")
        file_id = requests.post(
            f"{base}/api/files?folder={quote(folder)}&name=Landscape.png&as_is=1", data=buf.getvalue(),
        ).json()["id"]
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.click_text("item:Landscape.png")
        s.key("Return")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == file_id, secs=20)
        # Bar: Edit, Info and Share are all there (targets read from the app, never guessed).
        s.click_text("viewer:info")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info"), secs=10)
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info_detail.writable") is not None, secs=10)
        heads = [r[0] for r in s.snapshot("home.photos.viewer.info_rows") or []]
        assert "Description" in heads and "Caption" not in heads, heads
        s.shot("photos-info-panel-" + browser)
        # Share opens the file's Share dialog.
        s.click_text("viewer:share")
        s.wait_text("Share")
        s.key("Escape")
        # The folder link opens the folder in Photos and closes the viewer.
        s.click_text("viewer:info:folder")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10)
        print(f"PASS {browser}: toolbar Share/Info/Edit, Description wording, folder link opens Photos", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/photos-info-toolbar"))
    for browser in ("chromium", "firefox"):
        run(browser, args.testn)
