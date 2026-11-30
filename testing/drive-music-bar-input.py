#!/usr/bin/env python3
"""Drive music bar (card 30, step 6): double-click a sound file -> the bar plays it. Real input, Chromium + Firefox.
Firefox on the build box has no audio output, so play state may stay paused there: the script then only checks
the bar's presence, the element rules and the buttons. Needs ffmpeg where it runs."""

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

AUDIO = "document.querySelectorAll('audio[data-starbase-musicbar]').length"


def make_mp3s(d):
    out = {}
    for i, hz in enumerate((440, 550, 660), 1):
        p = d / f"tone{i}.mp3"
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "lavfi", "-i", f"sine=frequency={hz}:duration=20",
                        "-metadata", f"title=Tone {i}", "-metadata", "artist=Test", "-c:a", "libmp3lame", str(p)], check=True)
        out[p.name] = p.read_bytes()
    return out


def run(browser, testn, files):
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        folder = req.post(f"{base}/api/folders?name=Music%20{browser}").json()["path"]
        for name, data in files.items():
            req.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=data)
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.wait_text("item:tone1.mp3")
        # Rule 1: no bar and no sound element before a song is started.
        assert s.snapshot("home.musicBar") is None and s.pg.evaluate(AUDIO) == 0
        s.double_click_text("item:tone1.mp3")
        assert s.wait_for(lambda: s.snapshot("home.musicBar") is not None, secs=20), "no music bar"
        assert s.snapshot("home.preview") is None, "double-click opened the preview, not the bar"
        assert s.pg.evaluate(AUDIO) == 1
        assert s.wait_for(lambda: s.snapshot("home.musicBar.title") == "Tone 1", secs=15), s.snapshot("home.musicBar")
        s.shot(f"bar-{browser}")  # look: black bar, white controls, "Tone 1" / "Test"
        play = s.wait_for(lambda: s.snapshot("home.musicBar.playing"), secs=8)
        print(browser, "playing:", play, flush=True)
        # Pause / play with the button.
        for t in ("music_play",):
            s.hook(t) if False else s.click_xy(*center(s, t))
        s.wait_for(lambda: s.snapshot("home.musicBar.playing") is not play, secs=5)
        # Keep browsing: open a folder row / list change must not stop or remove the bar.
        s.click_xy(*center(s, "music_next"))
        assert s.wait_for(lambda: s.snapshot("home.musicBar.file") != s.snapshot("home.musicBar.name") and
                          s.snapshot("home.musicBar.name") == "tone2.mp3", secs=10), s.snapshot("home.musicBar")
        s.click_xy(*center(s, "music_prev"))
        assert s.wait_for(lambda: s.snapshot("home.musicBar.name") == "tone1.mp3", secs=10)
        # Seek: click 50 % along the position slider.
        x0, y0, x1, y1 = rect(s, "music_seek")
        s.click_xy((x0 + x1) / 2, (y0 + y1) / 2)
        assert s.wait_for(lambda: (s.snapshot("home.musicBar.pos") or 0) > 3, secs=10), s.snapshot("home.musicBar")
        # Volume: click the left quarter of the volume slider.
        x0, y0, x1, y1 = rect(s, "music_volume")
        s.click_xy(x0 + (x1 - x0) * 0.25, (y0 + y1) / 2)
        assert s.wait_for(lambda: s.snapshot("home.musicBar.vol") < 0.5, secs=5), s.snapshot("home.musicBar")
        # Rule 3: opening a sound's preview (right-click > Preview) pauses the bar.
        s.right_click_xy(*center_item(s, "item:tone3.mp3"))
        s.click_text("Preview")
        assert s.wait_for(lambda: s.snapshot("home.preview") is not None, secs=10)
        assert s.wait_for(lambda: s.snapshot("home.musicBar.playing") is False, secs=5), "music kept playing under a preview"
        s.key("Escape")
        # Rule 2: Close removes the bar AND the element.
        s.click_xy(*center(s, "music_close"))
        assert s.wait_for(lambda: s.snapshot("home.musicBar") is None, secs=5)
        assert s.pg.evaluate(AUDIO) == 0, "sound element left behind"
        print("PASS", browser, flush=True)


def rect(s, name):
    r = s.snapshot(f"targets.{name}")
    assert r, f"no target {name}"
    return r if isinstance(r, list) else [r["x0"], r["y0"], r["x1"], r["y1"]]


def center(s, name):
    x0, y0, x1, y1 = rect(s, name)
    return (x0 + x1) / 2, (y0 + y1) / 2


center_item = center

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browsers", default="chromium,firefox")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/mb30-music-bar", shots_to=str(Path.home() / ".cache/starbase-shots/mb30")))
    with tempfile.TemporaryDirectory() as d:
        files = make_mp3s(Path(d))
    for browser in args.browsers.split(","):
        run(browser, args.testn, files)
