#!/usr/bin/env python3
"""Photos > My Files shows whole pictures (never cropped), like the Photos timeline.

Seed first (the shapes set: portrait, landscape, panorama, tiny):
  python3 -I testing/seed.py --url <ready: URL> --set shapes
Then run this against the same test server. It opens Photos > My Files, checks each
picture's small preview keeps the picture's own shape, and saves a screenshot per theme.
"""

import argparse
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

JS = """async (id) => {
  const r = await fetch(`api/files/${id}/picture?size=256`);
  if (!r.ok) return {status: r.status};
  const b = await createImageBitmap(await r.blob());
  return {status: 200, w: b.width, h: b.height};
}"""


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        s.pg.evaluate("fetch('api/library-roots', {method: 'PUT', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({my_files: null, photos: {folder: 'Photos'}})})")
        time.sleep(1)
        s.pg.reload(wait_until="commit")
        assert s.wait_for(lambda: "home" in (s.snapshot() or {}), 60)
        time.sleep(3)
        s.hook("home:photos", on=True)
        time.sleep(2.5)
        time.sleep(3)
        assert s.wait_text("photo-exit")
        s.hook("home:photos:tab", tab="albums")
        time.sleep(2)
        s.click_text("My Files")
        assert s.wait_for(lambda: len(s.snapshot("home.photos.items") or []) >= 4), "no pictures listed"
        items = s.snapshot("home.photos.items")
        for it in items:
            if not str(it.get("name", "")).startswith("shape-"):
                continue
            got = s.pg.evaluate(JS, it["id"])
            assert got["status"] == 200, (it["name"], got)
            listed = it["width"] / it["height"]
            assert abs(got["w"] / got["h"] / listed - 1) < 0.03, ("cropped", it["name"], got, listed)
        s.shot(f"myfiles-{browser}")
        print(f"PASS {browser}: My Files previews keep each picture's shape", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-myfiles-preview-input", env="set -o pipefail &&"))
    for browser in ("chromium", "firefox"):
        check(browser, args.testn)
