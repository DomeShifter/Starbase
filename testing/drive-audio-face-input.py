#!/usr/bin/env python3
"""Drive sound preview (card #74): a file without album art shows the Starbase "sound playing"
panel above the controls (no black bar); its bars move while playing and rest while paused.
An mp3 WITH embedded art also shows the panel today (Drive does not read album art yet).
Runs in Chromium, light and dark. Firefox on the build box has no audio output (OnMediaSinkAudioError), so
there it only reaches the existing "can't play" card: use --browsers chromium there. Needs ffmpeg where it runs (CT105)."""

import argparse
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def make_mp3s(d):
    """Two 20 s tones: plain.mp3 (no art) and art.mp3 (an embedded cover picture)."""
    plain, cover, art = d / "plain.mp3", d / "cover.png", d / "art.mp3"
    ff = ["ffmpeg", "-loglevel", "error", "-y"]
    subprocess.run(ff + ["-f", "lavfi", "-i", "sine=frequency=440:duration=20", "-c:a", "libmp3lame", str(plain)], check=True)
    subprocess.run(ff + ["-f", "lavfi", "-i", "color=c=red:s=300x300", "-frames:v", "1", str(cover)], check=True)
    subprocess.run(
        ff + ["-i", str(plain), "-i", str(cover), "-map", "0:a", "-map", "1:v", "-c", "copy", "-id3v2_version", "3",
              "-metadata:s:v", "title=Album cover", "-metadata:s:v", "comment=Cover (front)", str(art)],
        check=True,
    )
    return {"plain.mp3": plain.read_bytes(), "art.mp3": art.read_bytes()}


def audio_state(s):
    return s.snapshot("home.preview.audio")


def run(browser, theme, testn, files):
    with Session(browser, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        folder = req.post(f"{base}/api/folders?name=Audio%20{browser}%20{theme}").json()["path"]
        for name, data in files.items():
            req.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=data)
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        for name in files:
            s.wait_text("item:" + name)
            s.click_text("item:" + name)
            s.key("Return")
            assert s.wait_for(lambda: audio_state(s) is not None, secs=20), f"{name}: no audio preview (home.preview={s.snapshot('home.preview')})"
            st = audio_state(s)
            assert st["face"] == "graphic", st
            assert s.snapshot("home.preview.element") == "audio"
            # The panel is a real target and sits above the page's <audio> element.
            face = s.snapshot("targets.audio_face")
            el = s.pg.evaluate("(() => { const e = document.querySelector('audio[data-starbase-preview]'); if (!e) return null;"
                               " const r = e.getBoundingClientRect(); return {top: r.top, bg: getComputedStyle(e).backgroundColor}; })()")
            print(browser, theme, name, "face target", face, "audio el", el, flush=True)
            assert el and el["bg"] in ("transparent", "rgba(0, 0, 0, 0)"), f"{name}: the controls still have a black box: {el}"
            # Autoplay may be blocked: press play on the element itself.
            s.pg.evaluate("document.querySelector('audio[data-starbase-preview]').play().catch(() => {})")
            assert s.wait_for(lambda: audio_state(s)["playing"], secs=10), f"{name}: never playing"
            s.shot(f"playing-{name[:-4]}-{browser}-{theme}")
            time.sleep(0.3)
            s.shot(f"playing2-{name[:-4]}-{browser}-{theme}")  # look: bar heights differ from the first shot
            s.pg.evaluate("document.querySelector('audio[data-starbase-preview]').pause()")
            assert s.wait_for(lambda: not audio_state(s)["playing"], secs=5), f"{name}: never paused"
            s.shot(f"paused-{name[:-4]}-{browser}-{theme}")  # look: bars at rest (4th bar tallest is 3rd)
            s.key("Escape")
            assert s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10)
        print(f"PASS {browser} {theme}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browsers", default="chromium,firefox")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/mu74-audio-face", shots_to=str(Path.home() / ".cache/starbase-shots/mu74")))
    with tempfile.TemporaryDirectory() as d:
        files = make_mp3s(Path(d))
    for browser in args.browsers.split(","):
        for theme in ("dark", "light"):
            run(browser, theme, args.testn, files)
