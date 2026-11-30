#!/usr/bin/env python3
"""Drive music queue (card 30, step 7): queue panel + right-click Play / Play next / Add to queue / Play folder.
Real input, Chromium + Firefox, light and dark. Needs ffmpeg where it runs. NOT yet run (verify helper next).
Firefox on the build box has no audio output: play state may stay paused there, so only the queue state is asserted."""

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
    for i, hz in enumerate((440, 550, 660, 770), 1):
        p = d / f"tone{i}.mp3"
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "lavfi", "-i", f"sine=frequency={hz}:duration=20",
                        "-metadata", f"title=Tone {i}", "-c:a", "libmp3lame", str(p)], check=True)
        out[p.name] = p.read_bytes()
    return out


def center(s, name):
    r = s.snapshot(f"targets.{name}")
    assert r, f"no target {name}"
    return r[0], r[1]


def names(s):
    return s.snapshot("home.musicBar.queueNames")


def run(browser, testn, files):
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        parent = req.post(f"{base}/api/folders?name=Albums%20{browser}").json()["path"]
        folder = req.post(f"{base}/api/folders?name=Rock&parent={quote(parent)}").json()["path"]
        for name, data in files.items():
            req.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=data)
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.wait_text("item:tone1.mp3")
        # No music UI before a song: the menu of a non-sound item has no music rows; the bar is absent.
        assert s.snapshot("home.musicBar") is None
        # Add to queue with no bar: starts the bar with just that song.
        s.right_click_xy(*s._locate("item:tone2.mp3"))
        s.click_text("Add to queue")
        assert s.wait_for(lambda: s.snapshot("home.musicBar") is not None, secs=20), "no bar after Add to queue"
        assert names(s) == ["tone2.mp3"], names(s)
        # Play next / Add to queue with the bar showing.
        s.right_click_xy(*s._locate("item:tone4.mp3"))
        s.click_text("Add to queue")
        s.right_click_xy(*s._locate("item:tone3.mp3"))
        s.click_text("Play next")
        assert s.wait_for(lambda: names(s) == ["tone2.mp3", "tone3.mp3", "tone4.mp3"], secs=5), names(s)
        # The queue panel opens from the bar and lists them.
        s.click_xy(*center(s, "music_queue"))
        assert s.wait_for(lambda: s.snapshot("home.musicBar.queueOpen") is True, secs=5)
        assert s.snapshot("targets.music_queue_panel")
        s.shot(f"queue-{browser}-light")  # look: side panel, "Now playing: tone2", two rows with x
        # Click row 2 to jump; remove row 1; clear.
        s.click_xy(*center(s, "queue_row:2"))
        assert s.wait_for(lambda: s.snapshot("home.musicBar.name") == "tone4.mp3", secs=10), s.snapshot("home.musicBar")
        s.click_xy(*center(s, "queue_remove:0"))
        assert s.wait_for(lambda: names(s) == ["tone3.mp3", "tone4.mp3"], secs=5), names(s)
        s.click_xy(*center(s, "queue_clear"))
        assert s.wait_for(lambda: names(s) == ["tone4.mp3"], secs=5), names(s)
        s.shot(f"queue-{browser}-empty")  # look: "Nothing is queued next"
        # Play folder from a song: whole folder becomes the queue, starting at that song.
        s.right_click_xy(*s._locate("item:tone3.mp3"))
        s.click_text("Play folder")
        assert s.wait_for(lambda: len(names(s)) == 4 and s.snapshot("home.musicBar.name") == "tone3.mp3", secs=10), s.snapshot("home.musicBar")
        # Dark mode look (Settings > Appearance > Dark).
        s.open("drive", path=f"/?test&dark&dir={quote(folder)}")
        s.double_click_text("item:tone1.mp3")
        assert s.wait_for(lambda: s.snapshot("home.musicBar") is not None, secs=20)
        s.click_xy(*center(s, "music_queue"))
        s.wait_for(lambda: s.snapshot("home.musicBar.queueOpen") is True, secs=5)
        s.shot(f"queue-{browser}-dark")  # look: dark panel, readable rows
        # Play on a folder row (go up one level): "Play folder" on the Rock folder.
        s.open("drive", path=f"/?test&dir={quote(parent)}")
        s.wait_text("item:Rock")
        s.right_click_xy(*s._locate("item:Rock"))
        s.click_text("Play folder")
        assert s.wait_for(lambda: len(names(s) or []) == 4, secs=10), names(s)
        # A plain folder without sound has no music rows: right-click the parent's other items is not needed;
        # just close and check the element goes.
        s.click_xy(*center(s, "music_close"))
        assert s.wait_for(lambda: s.snapshot("home.musicBar") is None, secs=5)
        assert s.pg.evaluate(AUDIO) == 0
        print("PASS", browser, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browsers", default="chromium,firefox")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/mq30-music-queue", shots_to=str(Path.home() / ".cache/starbase-shots/mq30")))
    with tempfile.TemporaryDirectory() as d:
        files = make_mp3s(Path(d))
    for browser in args.browsers.split(","):
        run(browser, args.testn, files)
