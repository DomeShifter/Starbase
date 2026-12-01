#!/usr/bin/env python3
"""Screenshots of the open photo with Info open at 1280 and 640, to put beside the card-info mockups.
Run: photos-info-mockup-shots.py --testn N [--only chromium]. Shots: ~/.cache/starbase-shots/info-mock."""
import argparse, io, sys, time
from pathlib import Path
from urllib.parse import quote
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run
import base64, struct

# A photo WITH camera data and GPS (copied from photos_info_input.py: shipped scripts cannot import siblings)
BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pii", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/ip")))


def _ifd(entries, start):
    entries = sorted(entries); table = 2 + 12 * len(entries) + 4
    out, tail = struct.pack("<H", len(entries)), b""
    for tag, typ, count, data in entries:
        if len(data) <= 4: out += struct.pack("<HHI", tag, typ, count) + data.ljust(4, b"\0")
        else:
            out += struct.pack("<HHII", tag, typ, count, start + table + len(tail)); tail += data + (b"\0" if len(data) % 2 else b"")
    return out + b"\0\0\0\0" + tail


def _a(tag, s): b = s.encode() + b"\0"; return (tag, 2, len(b), b)
def _r(tag, n, d): return (tag, 5, 1, struct.pack("<2I", n, d))
def _s(tag, v): return (tag, 3, 1, struct.pack("<H", v))
def _dms(tag, deg):
    d = abs(deg); w = int(d); m = int((d - w) * 60); s = round(((d - w) * 60 - m) * 60 * 10000)
    return (tag, 5, 3, struct.pack("<6I", w, 1, m, 1, s, 10000))


def rich_jpeg():
    ifd0 = [_a(0x10E, "Sunset over the harbour"), _a(0x10F, "Acme"), _a(0x110, "Pixelator 9"), _a(0x13B, "Ada Example"), _a(0x8298, "(c) Ada Example")]
    exif = [_r(0x829A, 1, 250), _r(0x829D, 18, 10), _s(0x8827, 400), _a(0x9003, "2025:06:14 19:05:33"), _a(0x9011, "+01:00"),
            _r(0x920A, 69, 10), _s(0xA405, 26), _a(0xA420, "UID-0123456789"), _a(0xA434, "Acme 24mm f/1.8")]
    gps = [_a(1, "N"), _dms(2, 51.5074), _a(3, "W"), _dms(4, 0.1278), (5, 1, 1, b"\0"), _r(6, 35, 1)]
    ptr = lambda t: (t, 4, 1, b"\0\0\0\0")
    pos = 8 + len(_ifd(ifd0 + [ptr(0x8769), ptr(0x8825)], 8))
    ifd0 += [(0x8769, 4, 1, struct.pack("<I", pos))]; e = _ifd(exif, pos)
    ifd0 += [(0x8825, 4, 1, struct.pack("<I", pos + len(e)))]
    tiff = b"Exif\0\0II*\0" + struct.pack("<I", 8) + _ifd(ifd0, 8) + e + _ifd(gps, pos + len(e))
    app1 = b"\xff\xe1" + struct.pack(">H", len(tiff) + 2) + tiff
    return BASE_JPEG[:2] + app1 + BASE_JPEG[2:]




def run(browser, testn):
    with Session(browser, testn=testn, outdir="shots", theme="dark") as s:
        s.sign_in("ada")
        base, rq = s.base, s.pg.request
        folder = rq.post(f"{base}/api/folders?name=Mock%20{browser}").json()["path"]
        fid = rq.post(f"{base}/api/files?folder={quote(folder)}&name=Landscape.jpg&as_is=1", data=rich_jpeg()).json()["id"]
        # open through the Photos library so the indexed date and GPS (When, Where) are known
        s.open("drive"); s.hook("home:folder", path=folder); time.sleep(2); s.hook("home:photos", on=True); time.sleep(2)
        s.hook("home:photos:enable"); time.sleep(10); s.hook("home:photos:tab", tab="photos")
        s.hook("home:photos:open", index=0); time.sleep(3)
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == fid, secs=20)
        s.click_text("viewer:info")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info"), secs=10)
        for w in (1280, 960, 640):
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)
            t = s.snapshot("targets") or {}
            print(browser, w, sorted((k, v[0]) for k, v in t.items() if k.startswith("viewer:") and k.count(":") == 1), flush=True)
            s.shot(f"mock-{browser}-{w}")


if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("--testn", type=int, required=True); p.add_argument("--remote", action="store_true"); p.add_argument("--only", default="chromium,firefox")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/photos-info-mock", shots_to=str(Path.home() / ".cache/starbase-shots/info-mock")))
    for b in a.only.split(","): run(b, a.testn)
