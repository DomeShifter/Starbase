#!/usr/bin/env python3
"""Screenshots for Photos > My Files, Drive grid and a video poster, plus the picture?size= guards.

Run: photos-myfiles-looks.py --testn N | --base URL  [--tag name]
Photo Mode is always dark (no light theme), so the Drive grid is the light view.
"""
import argparse
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

SIZES = """async (id) => {
  const o = {};
  for (const q of ["size=256", "size=999", "size=0", "size=abc", ""]) {
    const r = await fetch(`api/files/${id}/picture?${q}`);
    const b = r.ok ? await createImageBitmap(await r.blob()) : null;
    o[q || "none"] = [r.status, b ? b.width : 0, b ? b.height : 0];
  }
  return o;
}"""


def run(browser, a):
    with Session(browser, testn=a.testn, base=a.base) as s:
        s.sign_in()
        s.open("drive")
        tag = f"{a.tag}-{browser}"
        s.hook("home:folder", path="ada/seed-shapes")
        time.sleep(2.5)
        s.shot(f"{tag}-drive-grid")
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
        s.shot(f"{a.tag}-pre"); print("targets", list((s.snapshot("targets") or {}).keys())[:40], flush=True)
        s.click_text("Starbase Drive")
        time.sleep(2)
        print("folders:", [k for k in s.snapshot("targets") if k.startswith("photos:folder")], flush=True)
        s.click_text("photos:folder:ada/seed-shapes")
        time.sleep(2)
        assert s.wait_for(lambda: len(s.snapshot("home.photos.items") or []) >= 4)
        time.sleep(3)
        s.shot(f"{tag}-myfiles")
        items = s.snapshot("home.photos.items")
        print(browser, "items:", [(i.get("name"), i.get("width"), i.get("height"), i.get("kind")) for i in items][:12], flush=True)
        print(browser, "sizes:", s.pg.evaluate(SIZES, items[0]["id"]), flush=True)
        # logged-out request for the same file
        print(browser, "anon:", s.pg.evaluate("async (id) => { const r = await fetch(`api/files/${id}/picture?size=256`, {credentials: 'omit'}); return r.status; }", items[0]["id"]), flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--testn", type=int)
    p.add_argument("--base")
    p.add_argument("--tag", default="x")
    p.add_argument("--browsers", default="chromium,firefox")
    p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-myfiles-looks", pyname="l.py",
                              shots_to=str(Path.home() / ".cache/starbase-shots/p35"), env="set -o pipefail &&"))
    for b in a.browsers.split(","):
        run(b, a)
