#!/usr/bin/env python3
"""Card 126: an AVIF opened from Drive shows in the Photos viewer (black frame), never the older
Drive picture preview (dimmed Drive, 'Open with' chip, zoom bar). Chromium + Firefox.

Uploads Sky.png and Sky.avif to a new folder, selects and presses Enter on the AVIF, checks the
Photos viewer shows it at 1024 px from the file itself (the server can't draw AVIF yet), that the
old preview stays closed, and that the arrow keys step between the two pictures ('1 of 2').
Needs Pillow with AVIF support (Pillow >= 11.2 wheels): fails loudly if it can't write one.
"""
import argparse
import io
import sys
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def picture(fmt, colour):
    from PIL import Image

    buf = io.BytesIO()
    Image.new("RGB", (300, 180), colour).save(buf, fmt)
    return buf.getvalue()


def run(browser, testn):
    avif = picture("AVIF", "#c03155")  # raises if this Pillow can't write AVIF: a FAIL, not a skip
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        base, requests = s.base, s.pg.request
        folder = requests.post(f"{base}/api/folders?name=Avif%20{browser}").json()["path"]
        ids = {}
        for name, body in (("Sky.png", picture("PNG", "#3155c0")), ("Sky.avif", avif)):
            ids[name] = requests.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=body).json()["id"]
        urls = []
        s.pg.on("request", lambda r: urls.append(r.url))
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.click_text("item:Sky.avif")
        s.key("Return")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids["Sky.avif"], secs=20), "AVIF did not open in the Photos viewer"
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.showing") in ("1024", "original"), secs=20), s.snapshot("home.photos.viewer.showing")
        assert s.snapshot("home.preview") is None, "the older Drive preview opened too"
        assert any(f"/api/files/{ids['Sky.avif']}/raw" in u for u in urls), "AVIF was not fetched as the file itself"
        s.shot("card126-avif-" + browser)
        # Both pictures are in the viewer's list ('1 of 2'): Sky.avif sorts first, the right arrow reaches Sky.png.
        s.key("ArrowRight")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids["Sky.png"], secs=10), "right arrow did not reach Sky.png"
        s.key("ArrowLeft")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids["Sky.avif"], secs=10), "left arrow did not come back"
        s.key("Escape")
        s.key("Escape")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10)
        assert s.snapshot("home.preview") is None
        print(f"PASS {browser}: AVIF from Drive opened in the Photos viewer, older preview never shown", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card126-avif-viewer"))
    for browser in ("chromium", "firefox"):
        run(browser, args.testn)
