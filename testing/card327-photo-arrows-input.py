#!/usr/bin/env python3
"""Card 327 (James: "when looking at a photo in a folder with more than one photo, using the left and
right arrow keys should cycle through the images", in Firefox > Photos > All photos).

Real input (xdotool mouse and keys), Firefox first then Chromium. Four pictures taken in two
different months are seeded in the run's own folder. For each place a picture opens from:
  1. Photos > All photos: click the folder in the side menu, then "All photos", then a tile;
  2. Drive: click the folder in the side menu, then double-click a picture;
the viewer must be open on a picture (positive control), the real Right key must show another
picture and the real Left key the first one again. A read error or a viewer that never opened =
INVALID/FAIL, never a pass.

Run: SLOT=<slot> SB_CARD=327 starbase-browser-kit run c327 testing/card327-photo-arrows-input.py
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


def tree_click(s, prefix, folder):
    """A real click on a side-menu folder row: the run's folder if its row is shown, else its
    parent's (My files). Either gives the tree its keyboard focus row, as for James."""
    def rows():
        return [t for t in (s.snapshot().get("targets") or {}) if t.startswith(prefix)]
    have = rows()
    pick = lambda path: next((prefix + k + path for k in ("", "m:") if prefix + k + path in have), None)  # Drive's ids start with m:
    want = pick(folder)
    if want is None:
        parent = pick(folder.rsplit("/", 1)[0])
        if parent is None:
            raise U.SetupError(f"no side-menu row for {folder} or its parent: have {have[:20]}")
        s.click_text(parent); time.sleep(3)
        have = rows()
        want = pick(folder)
        if want is None:
            print(f"(clicked {parent}; the folder's own row is not shown)", flush=True)
            return
    s.click_text(want); time.sleep(3)
    print(f"(clicked {want})", flush=True)


def step(s, tag, where, wrong):
    """The viewer is open: Right shows another picture, Left comes back."""
    first = s.snapshot("home.photos.viewer.id")
    if first is None:
        wrong.append(f"{tag} {where}: could not read the open picture (home.photos.viewer.id)")
        return
    s.key("Right")
    moved = s.wait_for(lambda: s.snapshot("home.photos.viewer.id") not in (None, first), secs=8)
    after_right = s.snapshot("home.photos.viewer.id")
    s.shot(f"c327-{tag}-{where.replace(' ', '-')}-right")
    if not moved:
        print(f"FAIL {tag} {where}: Right did not move ({first!r} -> {after_right!r})", flush=True)
        wrong.append(f"{tag} {where}: Right did not move (shown {first!r}, after Right {after_right!r})")
        return
    s.key("Left")
    back = s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == first, secs=8)
    after_left = s.snapshot("home.photos.viewer.id")
    if not back:
        print(f"FAIL {tag} {where}: Left did not come back", flush=True)
        wrong.append(f"{tag} {where}: Left did not come back ({after_right!r} -> {after_left!r}, wanted {first!r})")
        return
    print(f"PASS {tag} {where}: Right {first} -> {after_right}, Left -> {after_left}", flush=True)


def run(browser):
    wrong = []
    tag = f"[{browser}]"
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        with U.setup_phase("seed and open Photos"):
            s.sign_in("ada")
            req = s.pg.request
            name = f"C327 {browser} {int(time.time())}"
            folder = req.post(f"{s.base}/api/folders?name={quote(name)}").json()["path"]
            seeds = [("a", "#c03155", "2026:03:04 10:00:00"), ("b", "#3155c0", "2026:03:20 10:00:00"),
                     ("c", "#31c055", "2026:05:02 10:00:00"), ("d", "#c0a031", "2026:05:19 10:00:00")]
            ids = []
            for n, col, taken in seeds:
                r = req.post(f"{s.base}/api/files?folder={quote(folder)}&name=c327-{browser}-{n}.jpg&as_is=1", data=jpeg(col, taken))
                ids.append(r.json()["id"])
            s.open("drive", path=f"/?test&dir={quote(folder)}")
            s.hook("home:photos", on=True); time.sleep(2); s.hook("home:photos:enable"); time.sleep(5)
            assert s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= 4, secs=120), \
                f"not indexed: count={s.snapshot('home.photos.count')}"
            # As James goes: a folder in the side menu, then All photos, then a picture (real clicks).
            tree_click(s, "photos:tree:row:", folder)
            s.click_text("photos:menu:view:all"); time.sleep(3)
            s.click_text("photos:tile:1")
            assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is not None, secs=15), \
                "positive control: clicking tile 1 did not open the viewer"
        s.shot(f"c327-{browser}-allphotos-open")
        step(s, tag, "All photos", wrong)
        s.key("Escape")
        s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10)
        with U.setup_phase("open the Drive folder from the side menu"):
            s.hook("home:photos", on=False); time.sleep(2)
            s.open("drive", path=f"/?test&dir={quote(folder)}"); time.sleep(3)
            tree_click(s, "drive:tree:row:", folder)
            s.hook("home:folder", path=folder); time.sleep(3)  # back in the run's folder (a hook: no click)
            s.double_click_text(f"item:c327-{browser}-b.jpg")
            assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[1], secs=20), \
                f"positive control: the Drive picture did not open: {s.snapshot('home.photos.viewer')}"
        step(s, tag, "Drive folder", wrong)
    return wrong


def main():
    browsers = [os.environ["SBK_BROWSER"]] if os.environ.get("SBK_BROWSER") else ["firefox", "chromium"]
    wrong = []
    for b in browsers:
        wrong += run(b)
    if wrong:
        sys.exit(1)
    print("PASS all", flush=True)


if __name__ == "__main__":
    main()
