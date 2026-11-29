#!/usr/bin/env python3
"""Drive preview: a file the browser's player can't play shows a message with Download (cards #29/#30, PR 2).

Files (made here, no ffmpeg needed for the sure cases): broken.mp4 and broken.mp3 are plain bytes with a media name:
every browser reports a player error for them, so they MUST show the card. The device-dependent cases (hevc.mp4,
h264.mkv, made with ffmpeg when it is on this machine) are checked for consistency: if the page's player has an error the
card must be up, if it plays the card must not be.

Real input: double-click a file, wait, click the card's Download (a real download must start), Esc closes.

Run: python3 -I testing/media-cant-play-input.py --testn <n> [--browser chromium|firefox]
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
from starbase_ui import Session, ship_and_run

PREFIX = "cantplay-"
VIDEO_IN = ["-f", "lavfi", "-i", "testsrc=duration=2:size=160x120:rate=15"]
MAYBE = {
    "hevc.mp4": VIDEO_IN + ["-c:v", "libx265", "-tag:v", "hvc1", "-pix_fmt", "yuv420p"],
    "h264.mkv": VIDEO_IN + ["-c:v", "libx264", "-pix_fmt", "yuv420p"],
}
SURE = ["broken.mp4", "broken.mp3"]
PROBE = "() => { const e = document.querySelector('video, audio'); return e ? {tag: e.tagName.toLowerCase(), err: e.error ? e.error.code : 0, t: e.currentTime} : null; }"


def make(out: Path) -> dict:
    files = {PREFIX + n: b"this is not really a media file\n" * 40 for n in SURE}
    if shutil.which("ffmpeg"):
        for name, args in MAYBE.items():
            p = out / name
            if subprocess.run(["ffmpeg", "-v", "error", "-y", *args, str(p)], capture_output=True).returncode == 0:
                files[PREFIX + name] = p.read_bytes()
    return files


def open_file(s, name):
    s.double_click_text("item:" + name)
    assert s.wait_for(lambda: s.snapshot("home.preview.content") not in (None, "loading"), secs=20), "preview did not open " + name


def run(browser, testn, here):
    wrong = []
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        folder = req.post(f"{base}/api/folders?name=CantPlay%20{browser}%20{int(time.time())}").json()["path"]
        names = [p.name for p in here.glob(PREFIX + "*")]
        assert names, "no sample files next to the script: start it without --remote"
        for n in names:
            req.post(f"{base}/api/files?folder={quote(folder)}&name={n}&as_is=1", data=(here / n).read_bytes())
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        for n in sorted(names):
            s.wait_text("item:" + n)
            open_file(s, n)
            sure = n[len(PREFIX):] in SURE
            card = s.wait_for(lambda: s.snapshot("home.preview.cant_play"), secs=15 if sure else 6)
            probe = s.pg.evaluate(PROBE)
            print(browser, n, "card" if card else "no card", "player", probe, flush=True)
            if sure and not card:
                wrong.append(f"{n}: no 'can't play' card")
            if card and probe is not None:
                wrong.append(f"{n}: card shown but a player element is still on the page")
            if not sure and not card and probe and probe["err"]:
                wrong.append(f"{n}: player error {probe['err']} but no card")
            if card:
                targets = s.snapshot().get("targets") or {}
                if "cant_play_card" not in targets or "cant_play_download" not in targets:
                    wrong.append(f"{n}: card targets missing")
                s.shot("cantplay-" + n + "-" + browser)
                with s.pg.expect_download(timeout=15000) as dl:
                    s.click_text("cant_play_download")
                print(browser, n, "download started:", dl.value.suggested_filename, flush=True)
                if not dl.value.suggested_filename.endswith(n[len(PREFIX):]):
                    wrong.append(f"{n}: downloaded as {dl.value.suggested_filename!r}")
            s.key("Escape")
            if not s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10):
                wrong.append(f"{n}: preview did not close")
        # Opening a good file after a failed one must not inherit the card (h264-less box: skip when no mkv/hevc).
    return wrong


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browser", choices=["chromium", "firefox"], action="append")
    args = parser.parse_args()
    if not args.remote:
        with tempfile.TemporaryDirectory() as tmp:
            extra = make(Path(tmp))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/vid-cant-play", extra=extra, shots_to=str(Path.home() / ".cache/starbase-shots/vid")))
    wrong = []
    for b in args.browser or ["chromium", "firefox"]:
        wrong += [f"{b}: {w}" for w in run(b, args.testn, Path(__file__).resolve().parent)]
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
