#!/usr/bin/env python3
"""Card 287 (list E: the film is drawn by the browser): in the Photos viewer, Space on an open video
plays/pauses the <video> and the slideshow strip does not show. (Stills: kittest, viewer.rs.)

Real input: open a seeded test video in Photos, wait until it plays, press Space (real key) -> the
element is paused, press again -> it plays; the "viewer:slideshow" target never appears.

Run: sb-run-script testing/card287-space-video-input.py --testn <n> --up   (SLOT=<slot>)
"""
import argparse
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U
from starbase_ui import Session, ship_and_run

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
PROBE = "() => { const e = document.querySelector('video'); return e ? {paused: e.paused, t: e.currentTime, err: e.error ? e.error.code : 0} : null; }"


def make(out: Path) -> dict:
    with U.setup_phase("make video"):
        assert shutil.which("ffmpeg"), "no ffmpeg on this box"
        p = out / "tmp.webm"
        r = subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=120:size=320x240:rate=15", "-c:v", "libvpx", "-b:v", "150k", str(p)], capture_output=True)
        assert r.returncode == 0, r.stderr[-300:]
        return {"c287.webm": p.read_bytes()}


def run(browser, testn, here):
    wrong = []
    with Session(browser, testn=testn, outdir="shots", theme="dark") as s:
        with U.setup_phase("seed and open"):
            s.sign_in("ada")
            folder = s.pg.request.post(f"{s.base}/api/folders?name=C287%20{browser}%20{int(time.time())}").json()["path"]
            s.pg.request.post(f"{s.base}/api/files?folder={quote(folder)}&name=c287.webm&as_is=1", data=(here / "c287.webm").read_bytes())
            s.open("drive", path=f"/?test&dir={quote(folder)}")
            s.hook("home:photos", on=True); time.sleep(2); s.hook("home:photos:enable"); time.sleep(5)
            assert s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= 1, secs=120), "not indexed"
            s.click_text("photos:tile:0")
            assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is not None, secs=15), "viewer did not open"
            assert s.wait_for(lambda: ((s.pg.evaluate(PROBE) or {}).get("t") or 0) > 0.5, secs=30), "video never played"
        tag = f"[{browser}]"
        s.key("Space")
        a = s.pg.evaluate(PROBE)
        time.sleep(0.5)
        t1 = s.pg.evaluate(PROBE)
        if not (a and a["paused"] and t1["t"] - a["t"] < 0.3):
            wrong.append(f"{tag} Space did not pause: {a} then {t1}")
        s.key("Space")
        time.sleep(1.2)
        b = s.pg.evaluate(PROBE)
        if not (b and not b["paused"] and b["t"] > t1["t"] + 0.3):
            wrong.append(f"{tag} Space did not play again: {t1} then {b}")
        tg = s.snapshot().get("targets") or {}
        if "viewer:slideshow" in tg:
            wrong.append(f"{tag} slideshow strip showed")
        print(("FAIL " if wrong else "PASS ") + f"{tag} Space pause/play video, no slideshow strip: {a} {b}", flush=True)
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--remote", action="store_true")
    ap.add_argument("--browser", choices=["chromium", "firefox"], action="append")
    args = ap.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/c287", extra=None, shots_to=str(Path.home() / ".cache/starbase-shots/c287")))
    wrong = []
    here = Path(__file__).resolve().parent
    if not (here / "c287.webm").exists():  # made on the browser box, which has ffmpeg
        for k, v in make(here).items():
            (here / k).write_bytes(v)
    for b in args.browser or ["chromium", "firefox"]:
        wrong += run(b, args.testn, Path(__file__).resolve().parent)
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
