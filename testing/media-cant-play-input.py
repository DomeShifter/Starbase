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
    "ok.mp4": VIDEO_IN + ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-movflags", "+faststart"],
}
PLAYABLE = ["ok.mp4"]  # plays in every browser: a card here is a false 'cant play'

SURE = ["broken.mp4", "broken.mp3"]
PROBE = "() => { const e = document.querySelector('video, audio'); return e ? {tag: e.tagName.toLowerCase(), err: e.error ? e.error.code : 0, t: e.currentTime} : null; }"


def make(out: Path) -> dict:
    files = {PREFIX + n: b"this is not really a media file\n" * 40 for n in SURE}
    if shutil.which("ffmpeg"):
        for name, args in MAYBE.items():
            p = out / name
            if subprocess.run(["ffmpeg", "-v", "error", "-y", *args, str(p)], capture_output=True).returncode == 0:
                files[PREFIX + name] = p.read_bytes()
        pic = out / "cpic.png"
        if subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0x3155c0:s=64x48", "-frames:v", "1", str(pic)], capture_output=True).returncode == 0:
            files["cpic.png"] = pic.read_bytes()
    return files


def open_file(s, name):
    s.double_click_text("item:" + name)
    assert s.wait_for(lambda: s.snapshot("home.preview.content") not in (None, "loading"), secs=20), "preview did not open " + name


def run(browser, testn, here, theme):
    wrong = []
    with Session(browser, testn=testn, outdir="shots", theme=theme) as s:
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
            if n[len(PREFIX):] in PLAYABLE:
                time.sleep(3)
                if s.snapshot("home.preview.cant_play") or (s.pg.evaluate(PROBE) or {}).get("tag") != "video":
                    wrong.append(f"{n}: playable file got a card or no player")
                print(browser, theme, n, "plays, no card:", s.pg.evaluate(PROBE), flush=True)
                s.shot("cantplay-play-" + browser + "-" + theme)
                s.key("Escape")
                s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10)
                continue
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
                s.shot("cantplay-" + n + "-" + browser + "-" + theme)
                with s.pg.expect_download(timeout=15000) as dl:
                    s.click_text("cant_play_download")
                print(browser, n, "download started:", dl.value.suggested_filename, flush=True)
                if not dl.value.suggested_filename.endswith(n[len(PREFIX):]):
                    wrong.append(f"{n}: downloaded as {dl.value.suggested_filename!r}")
            s.key("Escape")
            if not s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10):
                wrong.append(f"{n}: preview did not close")
        # Photos viewer (always dark): broken.mp4 + ok.mp4 + a picture in an indexed folder.
        wrong += photos_check(s, base, req, here, names, browser, theme)
    return wrong


def photos_check(s, base, req, here, names, browser, theme):
    wrong = []
    pf = req.post(f"{base}/api/folders?name=CantPlayPhotos%20{browser}%20{theme}%20{int(time.time())}").json()["path"]
    for n in names:
        if n[len(PREFIX):] in ("broken.mp4", "ok.mp4"):
            req.post(f"{base}/api/files?folder={quote(pf)}&name={n}&as_is=1", data=(here / n).read_bytes())
    req.post(f"{base}/api/files?folder={quote(pf)}&name=cpic.png&as_is=1", data=(here / "cpic.png").read_bytes())
    s.open("drive", path=f"/?test&dir={quote(pf)}")
    s.wait_text("item:cpic.png")
    s.hook("home:photos", on=True); time.sleep(2); s.hook("home:photos:enable"); time.sleep(5)
    assert s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= 3, secs=90), "photos: not indexed " + str(s.snapshot("home.photos.count"))
    seen = {}
    for i in range(3):
        s.click_text(f"photos:tile:{i}")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is not None, secs=15), "viewer did not open"
        time.sleep(4)
        v = s.snapshot("home.photos.viewer")
        card = bool(v.get("cant_play"))
        probe = s.pg.evaluate(PROBE)
        print(browser, theme, "photos tile", i, "card" if card else "no card", "player", probe, flush=True)
        key = "pic" if probe is None and not card else ("card" if card else "ok")
        seen[key] = seen.get(key, 0) + 1
        if card:
            tg = s.snapshot().get("targets") or {}
            if "cant_play_card" not in tg or "cant_play_download" not in tg or probe is not None:
                wrong.append("photos: card targets missing or player still on page")
            s.shot("cantplay-photos-" + browser + "-" + theme)
            with s.pg.expect_download(timeout=15000) as dl:
                s.click_text("cant_play_download")
            print(browser, "photos download started:", dl.value.suggested_filename, flush=True)
            if not dl.value.suggested_filename.endswith("broken.mp4"):
                wrong.append("photos: downloaded as " + dl.value.suggested_filename)
            s.key("Right")
            time.sleep(1)
            if s.snapshot("home.photos.viewer") is None:
                wrong.append("photos: arrow key closed the viewer")
        elif probe:
            s.shot("cantplay-photos-play-" + browser + "-" + theme)
        s.key("Escape")
        s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10)
    if seen != {"pic": 1, "card": 1, "ok": 1}:
        wrong.append(f"photos: expected one picture, one card, one playing video, got {seen}")
    return wrong


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browser", choices=["chromium", "firefox"], action="append")
    parser.add_argument("--theme", choices=["light", "dark"], action="append")
    args = parser.parse_args()
    if not args.remote:
        with tempfile.TemporaryDirectory() as tmp:
            extra = make(Path(tmp))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/vid-cant-play", extra=extra, shots_to=str(Path.home() / ".cache/starbase-shots/vid")))
    wrong = []
    for b in args.browser or ["chromium", "firefox"]:
        for th in args.theme or ["light", "dark"]:
            wrong += [f"{b}/{th}: {w}" for w in run(b, args.testn, Path(__file__).resolve().parent, th)]
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
