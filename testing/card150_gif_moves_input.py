#!/usr/bin/env python3
"""Card 150: an animated GIF (and WebP) moves and loops in the Photos viewer, opened from Drive and
from Photos; grids stay still; Edit is hidden on the moving picture only; the page <img> is gone
when the viewer closes or steps to another picture. Chromium + Firefox, run by the builder/verifier:
    SBK_BROWSER=chromium starbase-browser-kit run g150 testing/card150_gif_moves_input.py   (or: python3 <this> --testn N)
Real code, no steps list. Seeds with Pillow (3-colour 300 ms loop GIF, a still GIF, a JPEG)."""
import argparse
import io
import json
import subprocess
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

IMG = "starbase-photo-moving"
COLOURS = [(220, 30, 30), (30, 200, 30), (30, 30, 220)]


def gif(frames):
    from PIL import Image

    ims = [Image.new("RGB", (300, 180), c).convert("P", palette=Image.ADAPTIVE) for c in COLOURS[:frames]]
    buf = io.BytesIO()
    ims[0].save(buf, "GIF", save_all=len(ims) > 1, append_images=ims[1:], duration=300, loop=0)
    return buf.getvalue()


def jpeg():
    from PIL import Image

    buf = io.BytesIO()
    Image.new("RGB", (300, 180), (200, 200, 30)).save(buf, "JPEG")
    return buf.getvalue()


def has_img(s):
    return bool(s.pg.evaluate(f"!!document.getElementById('{IMG}')"))


def edit_shown(s):
    return "viewer:edit" in (s.snapshot().get("targets") or {})


def centre_colours(s, secs=2.0):
    """Dominant colour at the middle of the viewer, sampled from real screenshots over `secs`."""
    from PIL import Image

    seen = []
    end = time.time() + secs
    while time.time() < end:
        im = Image.open(io.BytesIO(s.pg.screenshot())).convert("RGB")
        px = im.getpixel((im.width // 2, im.height // 2))
        seen.append(max(range(3), key=lambda i: px[i]) if max(px) > 120 else -1)
        time.sleep(0.15)
    return set(seen)


def opened(s, pid, secs=20):
    return s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == pid, secs=secs)


def close(s):
    s.key("Escape")
    if s.snapshot("home.photos.viewer") is not None:
        s.key("Escape")
    assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10), "Escape did not close the viewer"
    assert s.wait_for(lambda: not has_img(s), secs=5), "the moving <img> was left on the page after the viewer closed"


def check_moving(s, pid, tag, shot=None):
    assert opened(s, pid), f"{tag}: did not open"
    assert s.wait_for(lambda: s.snapshot("home.photos.viewer.moving") is True, secs=20), f"{tag}: not seen as animated: {s.snapshot('home.photos.viewer')}"
    assert s.wait_for(lambda: has_img(s), secs=10), f"{tag}: no moving <img>"
    colours = centre_colours(s) - {-1}
    assert len(colours) >= 2, f"{tag}: the picture did not change over 2 s: {colours}"
    assert not edit_shown(s), f"{tag}: Edit is shown on a moving picture"
    # Zoom in then out: the <img> follows (its box grows, then fits again).
    w0 = s.pg.evaluate(f"document.getElementById('{IMG}').getBoundingClientRect().width")
    s.hook("home:photos:key", key="zoomin"); s.hook("home:photos:key", key="zoomin"); time.sleep(1.5)
    z = s.snapshot("home.photos.viewer.zoom")
    w1 = s.pg.evaluate(f"document.getElementById('{IMG}').getBoundingClientRect().width")
    assert w1 > w0 * 1.1, f"{tag}: zoom in did not grow the picture ({w0} -> {w1}, viewer zoom {z})"
    s.key("0"); time.sleep(1.5)
    w2 = s.pg.evaluate(f"document.getElementById('{IMG}').getBoundingClientRect().width")
    assert abs(w2 - w0) < 2, f"{tag}: back to fit did not restore the size ({w0} vs {w2})"
    if shot:
        s.shot(shot)
    print(f"PASS {tag}: moves ({sorted(colours)}), Edit hidden, zoom follows", flush=True)


def run(browser, testn, theme="dark"):
    with Session(browser, testn=testn, theme=theme, outdir="shots") as s:
        s.sign_in("ada")
        base, rq = s.base, s.pg.request
        stamp = int(time.time()) % 100000
        folder = rq.post(f"{base}/api/folders?name=Gif%20{browser}%20{stamp}").json()["path"]
        ids = {}
        for name, body in ((f"Move{stamp}.gif", gif(3)), (f"Still{stamp}.gif", gif(1)), (f"Pic{stamp}.jpg", jpeg())):
            ids[name] = rq.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=body).json()["id"]
        mv, st, jp = (ids[f"Move{stamp}.gif"], ids[f"Still{stamp}.gif"], ids[f"Pic{stamp}.jpg"])
        # Drive: double-click opens the Photos viewer; it moves.
        s.open("drive", path=f"/?test&dir={quote(folder)}"); time.sleep(2)
        s.double_click_text(f"item:Move{stamp}.gif")
        check_moving(s, mv, f"{browser} drive", shot=f"card150-{browser}-drive")
        # Next / previous to the others: the <img> goes away, Edit is back; return: it moves again.
        for want, label in ((st, "still gif"), (jp, "jpeg")):
            for _ in range(4):
                if s.snapshot("home.photos.viewer.id") == want:
                    break
                s.key("Right")
                time.sleep(1)
            assert opened(s, want, 10), f"{browser}: could not step to the {label}"
            assert s.wait_for(lambda: not has_img(s), secs=5), f"{browser}: <img> stayed on the {label}"
            if label == "still gif":
                assert s.wait_for(lambda: s.snapshot("home.photos.viewer.moving") is False, secs=20), f"{browser}: still gif seen as moving"
            assert edit_shown(s), f"{browser}: Edit is missing on the {label}"
        for _ in range(4):
            if s.snapshot("home.photos.viewer.id") == mv:
                break
            s.key("Left")
            time.sleep(1)
        assert opened(s, mv, 10) and s.wait_for(lambda: has_img(s), secs=10), f"{browser}: stepping back lost the moving picture"
        close(s)
        # The grid tile stays still: no <img> on the page, and the Drive list is back.
        assert not has_img(s)
        # Photos: the same folder as the library.
        rq.put(f"{base}/api/library-roots", data=json.dumps({"my_files": None, "photos": {"folder": folder.split("/")[-1]}}), headers={"Content-Type": "application/json"})
        s.open("drive", tab="photos"); time.sleep(4)
        pics = s.snapshot("home.photos.count")
        idx = None
        for i in range(6):
            s.hook("home:photos:open", index=i); time.sleep(1.5)
            if s.snapshot("home.photos.viewer.id") == mv:
                idx = i
                break
            close(s)
        assert idx is not None, f"{browser}: the GIF was not found in the Photos library ({pics})"
        check_moving(s, mv, f"{browser} photos", shot=f"card150-{browser}-photos")
        close(s)
        print(f"PASS {browser}: Drive and Photos, close removes the <img>", flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--remote", action="store_true")
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--theme", default="dark")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card150-gif", shots_to=str(Path.home() / ".cache/starbase-shots/g150")))
    run(a.browser, a.testn, a.theme)
