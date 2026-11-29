#!/usr/bin/env python3
"""Drive preview: small picture opens at 100% (not scaled up); card thumbnail is corner-clipped."""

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
        folder = requests.post(f"{base}/api/folders?name=Preview%20{browser}").json()["path"]
        for name, size in (("Small.png", (200, 120)), ("Big.png", (3000, 2000))):
            buf = io.BytesIO()
            Image.new("RGB", size, "#3155c0").save(buf, "PNG")
            requests.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=buf.getvalue())
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.shot("drive-preview-grid-" + browser)  # look: thumbnails stay inside rounded corners
        s.click_text("item:Small.png")
        s.key("Return")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.scale") is not None, secs=20)
        assert abs(s.snapshot("home.photos.viewer.scale") - 1.0) < 0.01, "small picture must be 100%"
        s.key("Escape")
        s.click_text("item:Big.png")
        s.key("Return")
        assert s.wait_for(lambda: (s.snapshot("home.photos.viewer.scale") or 1.0) < 1.0, secs=20)
        print(f"PASS {browser}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/dpv-drive-preview"))
    for browser in ("chromium", "firefox"):
        run(browser, args.testn)
