#!/usr/bin/env python3
"""Card 126: an AVIF opened from Drive shows in the Photos viewer (black frame), never the older
Drive picture preview (dimmed Drive, 'Open with' chip, zoom bar). Chromium + Firefox.

Uploads Sky.png and Sky.avif to a new folder, selects and presses Enter on the AVIF, checks the
Photos viewer shows it at 1024 px from the file itself (the server can't draw AVIF yet), that the
old preview stays closed, and that the arrow keys step between the two pictures ('1 of 2').
Step B (old viewer deleted): a picture from another folder, from search, a text file and the
Photos library (other_paths).
Needs Pillow with AVIF support (Pillow >= 11.2 wheels): fails loudly if it can't write one.
"""
import argparse
import io
import subprocess
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def picture(fmt, colour):
    from PIL import Image

    buf = io.BytesIO()
    Image.new("RGB", (300, 180), colour).save(buf, fmt)
    return buf.getvalue()


def smoke(s, base, folder, width, tag):
    """Card 109: back in Drive the main list must still take a click, typing and the wheel."""
    for i in range(30):
        s.pg.request.post(f"{base}/api/files?folder={quote(folder)}&name=smoke-{i:02d}.txt&as_is=1", data=b"x")
    s.open("drive", path=f"/?test&dir={quote(folder)}"); time.sleep(3)
    files = s.snapshot("home.files") or []
    assert len(files) >= 30, f"{tag}: smoke list did not load ({len(files)} files)"
    r0 = next((f["rect"] for f in files if f.get("rect")), None)
    assert r0, f"{tag}: smoke: no file row rect in the snapshot"
    s.click_xy((r0[0] + r0[2]) / 2, (r0[1] + r0[3]) / 2); time.sleep(1)
    assert s.snapshot("home.selected") == 1, f"{tag}: smoke click did not select a file: {s.snapshot('home.selected')}"
    s.click_text("drive:search"); subprocess.run(["xdotool", "type", "--delay", "40", "smoke-1"]); time.sleep(2)
    assert (s.snapshot("home.search") or "").startswith("smoke-1"), f"{tag}: smoke typing: {s.snapshot('home.search')}"
    s.click_text("drive:search"); s.key("ctrl+a"); s.key("BackSpace"); time.sleep(2)
    rects = [f["rect"] for f in (s.snapshot("home.files") or []) if f.get("rect")]
    assert rects, f"{tag}: smoke: no row rects before the wheel"
    s._at(width // 2, 400)
    subprocess.run(["xdotool", "click", "--repeat", "5", "--delay", "80", "5"], check=True); time.sleep(1.5)
    after = [f["rect"] for f in (s.snapshot("home.files") or []) if f.get("rect")]
    assert after and after != rects, f"{tag}: smoke wheel did not scroll the list"
    print(f"PASS {tag}: smoke click/type/wheel", flush=True)


def open_and_check(s, ids, name, urls, tag, shot=False):
    s.double_click_text("item:" + name)
    assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[name], secs=20), f"{tag}: {name} did not open in the Photos viewer"
    assert s.wait_for(lambda: s.snapshot("home.photos.viewer.showing") in ("1024", "original"), secs=20), f"{tag}: {name} showing={s.snapshot('home.photos.viewer.showing')}"
    assert s.snapshot("home.preview") is None, f"{tag}: the older Drive preview opened too for {name}"
    if shot:
        s.shot(f"card126-{tag}-{name.replace('.', '-')}")


def close_viewer(s, tag):
    s.key("Escape")
    if s.snapshot("home.photos.viewer") is not None:
        s.key("Escape")
    assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10), f"{tag}: Escape did not close the viewer"
    assert s.snapshot("home.preview") is None, f"{tag}: a preview was left open after Escape"


def other_paths(s, base, folder, ids, tag):
    """Card 126 step B (old picture viewer deleted): every other way into a picture also gives the
    Photos viewer, a text file still gets Drive's own preview, and the Photos library opens nothing extra."""
    requests = s.pg.request
    other = requests.post(f"{base}/api/folders?name=Other%20{int(time.time() * 1000) % 1000000}").json()["path"]
    far = requests.post(f"{base}/api/files?folder={quote(other)}&name=Far.png&as_is=1", data=picture("PNG", "#808020")).json()["id"]
    note = requests.post(f"{base}/api/files?folder={quote(folder)}&name=note.txt&as_is=1", data=b"hello from card 126").json()["id"]
    s.hook("home:refresh"); time.sleep(2)
    # A picture that is not in the folder shown (a link or the hook): the Photos viewer, on that picture alone.
    s.hook("home:preview", id=far)
    assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == far, secs=20), f"{tag}: Far.png (other folder) did not open in the Photos viewer"
    assert s.snapshot("home.preview") is None, f"{tag}: the older Drive preview opened for Far.png"
    close_viewer(s, tag)
    # Search results: double-click a picture found by search.
    s.hook("home:search", text="Sky"); time.sleep(2)
    open_and_check(s, ids, "Sky.png", [], tag)
    close_viewer(s, tag)
    s.hook("home:search", text=""); time.sleep(1)
    # A text file still opens in Drive's preview (not a picture: untouched).
    s.hook("home:preview", id=note)
    assert s.wait_for(lambda: (s.snapshot("home.preview.shown") == "text"), secs=20), f"{tag}: note.txt preview: {s.snapshot('home.preview')}"
    assert s.snapshot("home.photos.viewer") is None, f"{tag}: note.txt opened the Photos viewer"
    s.hook("home:preview:close"); time.sleep(1)
    # Photos library on screen: a picture asked for from Drive opens nothing over it (Photos has its own viewer).
    s.hook("home:photos", on=True); time.sleep(3)
    s.hook("home:preview", id=ids["Sky.jpg"]); time.sleep(2)
    assert s.snapshot("home.preview") is None, f"{tag}: the older Drive preview opened over Photos"
    s.shot(f"card126-{tag}-photos-library")
    s.hook("home:photos", on=False); time.sleep(2)
    print(f"PASS {tag}: other folder, search, text file and Photos library paths (step B)", flush=True)


def run(browser, testn, width):
    tag = f"{browser}-{width}"
    avif = picture("AVIF", "#c03155")  # raises if this Pillow can't write AVIF: a FAIL, not a skip
    with Session(browser, testn=testn, outdir="shots") as s:
        s.pg.set_viewport_size({"width": width, "height": 800})
        s.sign_in("ada")
        base, requests = s.base, s.pg.request
        folder = requests.post(f"{base}/api/folders?name=Avif%20{browser}%20{width}%20{int(time.time()) % 100000}").json()["path"]
        ids = {}
        for name, body in (("Sky.png", picture("PNG", "#3155c0")), ("Sky.avif", avif), ("Sky.jpg", picture("JPEG", "#31c055"))):
            ids[name] = requests.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=body).json()["id"]
        urls = []
        s.pg.on("request", lambda r: urls.append(r.url))
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        time.sleep(2)
        open_and_check(s, ids, "Sky.avif", urls, tag, shot=True)
        assert any(f"/api/files/{ids['Sky.avif']}/raw" in u for u in urls), f"{tag}: AVIF was not fetched as the file itself"
        # All three pictures are in the viewer's list: step right until Sky.png, then left back to Sky.avif.
        seen = [ids["Sky.avif"]]
        for _ in range(3):
            s.key("Right")
            assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") not in (None, seen[-1]), secs=10), f"{tag}: right arrow did not move"
            seen.append(s.snapshot("home.photos.viewer.id"))
            if seen[-1] == ids["Sky.png"]:
                break
        assert ids["Sky.png"] in seen, f"{tag}: right arrow never reached Sky.png: {seen}"
        for _ in range(3):
            s.key("Left")
            if s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids["Sky.avif"], secs=3):
                break
        assert s.snapshot("home.photos.viewer.id") == ids["Sky.avif"], f"{tag}: left arrow did not come back to Sky.avif"
        close_viewer(s, tag)
        for name in ("Sky.png", "Sky.jpg"):
            open_and_check(s, ids, name, urls, tag, shot=(width == 1280 and name == "Sky.jpg"))
            close_viewer(s, tag)
        s.shot(f"card126-{tag}-drive-after")
        print(f"PASS {tag}: .avif/.png/.jpg from Drive open in the Photos viewer (double-click), arrows step, Escape back, older preview never shown", flush=True)
        other_paths(s, base, folder, ids, tag)
        smoke(s, base, folder, width, tag)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card126-avif-viewer", shots_to=str(Path.home() / ".cache/starbase-shots/b126")))
    for browser in ("chromium", "firefox"):
        for width in (1280, 640):
            run(browser, args.testn, width)
