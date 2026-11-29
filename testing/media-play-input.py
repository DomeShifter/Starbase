#!/usr/bin/env python3
"""Drive preview: which sound and video files really play, in Chromium and in Firefox (cards #29/#30, PR 1).

Makes a two-second sample of each type with ffmpeg ON THE MACHINE THAT STARTS THE SCRIPT (the build box has no
ffmpeg), uploads them, opens each one in Drive's preview with a real click + Enter, and reads from the page's own
<video>/<audio> element whether the playing time moves on or the browser reports an error.

It prints one table (and writes it to shots/media-play.md and .json). The table is the result: a file the browser
cannot decode is recorded, not a failure. The script only FAILS when Starbase itself is wrong: a sample was not
given the player (mkv still "No preview"), or the server sent the wrong content type (mov must be video/mp4).

Note: the browsers here are Playwright's own builds. Its Chromium has no licensed codecs (H.264, HEVC, AAC), so
"can't decode" there for mp4/mov/m4a says nothing about Google Chrome; the `canPlayType` column shows that case.

Run: python3 -I testing/media-play-input.py --testn <n>
Real Google Chrome instead of Playwright's Chromium (needs Chrome on the build box): STARBASE_CHROME=1 python3 testing/... (no -I:
it hides the variable); the column is then headed "chrome".
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

VIDEO_IN = ["-f", "lavfi", "-i", "testsrc=duration=2:size=160x120:rate=15"]
AUDIO_IN = ["-f", "lavfi", "-i", "sine=frequency=440:duration=2"]
H264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p"]
AAC = ["-c:a", "aac", "-b:a", "64k"]
# name, what is inside, ffmpeg arguments, the content type the server must send, what canPlayType is asked.
SAMPLES = [
    ("h264-aac.mp4", "mp4, H.264 + AAC", VIDEO_IN + AUDIO_IN + H264 + AAC, "video/mp4", 'video/mp4; codecs="avc1.42E01E, mp4a.40.2"'),
    ("hevc.mp4", "mp4, HEVC", VIDEO_IN + ["-c:v", "libx265", "-tag:v", "hvc1", "-pix_fmt", "yuv420p"], "video/mp4", 'video/mp4; codecs="hvc1.1.6.L93.B0"'),
    ("vp9.webm", "webm, VP9", VIDEO_IN + ["-c:v", "libvpx-vp9", "-b:v", "100k"], "video/webm", 'video/webm; codecs="vp9"'),
    ("h264.mkv", "mkv, H.264 + AAC", VIDEO_IN + AUDIO_IN + H264 + AAC, "video/x-matroska", 'video/x-matroska; codecs="avc1.42E01E"'),
    ("h264.mov", "mov, H.264 + AAC", VIDEO_IN + AUDIO_IN + H264 + AAC, "video/mp4", 'video/mp4; codecs="avc1.42E01E, mp4a.40.2"'),
    ("tone.mp3", "mp3", AUDIO_IN + ["-c:a", "libmp3lame"], "audio/mpeg", "audio/mpeg"),
    ("tone.flac", "flac", AUDIO_IN + ["-c:a", "flac"], "audio/flac", "audio/flac"),
    ("tone.m4a", "m4a, AAC", AUDIO_IN + AAC, "audio/mp4", 'audio/mp4; codecs="mp4a.40.2"'),
    ("tone.ogg", "ogg, Vorbis", AUDIO_IN + ["-c:a", "libvorbis"], "audio/ogg", 'audio/ogg; codecs="vorbis"'),
    ("tone.wav", "wav", AUDIO_IN + ["-c:a", "pcm_s16le"], "audio/wav", "audio/wav"),
]
PREFIX = "media-sample-"
MEDIA_ERRORS = {1: "aborted", 2: "network error", 3: "can't decode", 4: "format not supported"}

# What the page's own player says. Nothing is created here: the element is the one Drive's preview made.
PROBE = """(ask) => {
  const e = document.querySelector('video, audio');
  const can = document.createElement('video').canPlayType(ask);
  if (!e) return {can};
  return {can, tag: e.tagName.toLowerCase(), t: e.currentTime, paused: e.paused, ready: e.readyState, net: e.networkState,
          err: e.error ? e.error.code : 0, msg: e.error ? e.error.message : '', w: e.videoWidth || 0, dur: e.duration || 0};
}"""


def make_samples(out: Path) -> dict:
    """Runs ffmpeg once per sample; returns {file name: bytes}. A sample ffmpeg can't make here is left out."""
    made = {}
    for name, _, args, _, _ in SAMPLES:
        path = out / name
        r = subprocess.run(["ffmpeg", "-v", "error", "-y", *args, "-shortest", str(path)], capture_output=True, text=True)
        if r.returncode == 0 and path.stat().st_size > 0:
            made[PREFIX + name] = path.read_bytes()
        else:
            print(f"not made: {name}: {r.stderr.strip()[-200:]}", flush=True)
    return made


def play_one(s, name, ask):
    """Opens `name` in the preview the way a person does and watches the player for up to 12 s."""
    row = {"shown": None, "result": "", "detail": ""}
    s.click_text("item:" + name)
    s.key("Return")
    if not s.wait_for(lambda: s.snapshot("home.preview.content") not in (None, "loading"), secs=20):
        row["result"] = "PREVIEW DID NOT OPEN"
        return row
    row["shown"] = s.snapshot("home.preview.shown")
    first = last = None
    nudged = False
    end = time.time() + 12
    while time.time() < end:
        last = s.pg.evaluate(PROBE, ask)
        row["can"] = last.get("can") or "no"
        if "tag" not in last:
            time.sleep(0.3)
            continue
        first = first if first is not None else last["t"]
        if last["err"] or last["t"] - first > 0.3 or (last["dur"] and last["t"] >= last["dur"] - 0.05 and last["t"] > 0.3):
            break
        # Autoplay can be refused when the page has not been clicked: start it muted, the way a click on Play would.
        if last["paused"] and last["ready"] >= 2 and not nudged and time.time() > end - 8:
            s.pg.evaluate("() => { const e = document.querySelector('video, audio'); e.muted = true; e.play().catch(() => {}); }")
            nudged = True
        time.sleep(0.3)
    if last is None or "tag" not in last:
        row["result"] = "no player" if row["shown"] in ("video", "audio") else "NOT OFFERED (" + str(row["shown"]) + ")"
    elif last["err"]:
        row["result"] = "error: " + MEDIA_ERRORS.get(last["err"], str(last["err"]))
        row["detail"] = last["msg"][:80]
    elif last["t"] > 0.3:
        sound_only = last["tag"] == "video" and last["w"] == 0
        row["result"] = "plays" + (" (sound only, no picture)" if sound_only else "") + (" (after Play, autoplay refused)" if nudged else "")
    else:
        row["result"] = "does not start"
        row["detail"] = f"ready={last['ready']} net={last['net']} paused={last['paused']}"
    row["tag"] = (last or {}).get("tag")
    s.key("Escape")
    assert s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10), "preview did not close after " + name
    assert s.wait_for(lambda: s.pg.evaluate("() => !document.querySelector('video, audio')"), secs=5), "player left behind after " + name
    return row


def run(browser, testn, here):
    rows, wrong = {}, []
    files = {n: (here / (PREFIX + n)) for n, *_ in SAMPLES}
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        folder = req.post(f"{base}/api/folders?name=Media%20{browser}%20{int(time.time())}").json()["path"]
        ids = {}
        for name, path in files.items():
            if path.exists():
                ids[name] = req.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=path.read_bytes()).json()["id"]
        assert ids, "no sample files next to the script: start it without --remote on a machine that has ffmpeg"
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        assert s.pg.evaluate("() => !document.querySelector('video, audio')"), "a player exists before anything was opened (card #38)"
        for name, what, _, mime, ask in SAMPLES:
            if name not in ids:
                rows[name] = {"result": "sample not made", "shown": None}
                continue
            got = req.get(f"{base}/api/files/{ids[name]}/raw", headers={"range": "bytes=0-0"}).headers.get("content-type", "")
            s.wait_text("item:" + name)
            row = play_one(s, name, ask)
            row["type"] = got
            rows[name] = row
            print(browser, name, row, flush=True)
            if got != mime:
                wrong.append(f"{name}: content type {got!r}, wanted {mime!r}")
            want_shown = "video" if mime.startswith("video/") else "audio"
            if row["shown"] != want_shown:
                wrong.append(f"{name}: shown as {row['shown']!r}, wanted {want_shown!r}")
        # The way most people open a file: a double-click. The mkv must get the video player, not "No preview available".
        if "h264.mkv" in ids:
            s.double_click_text("item:h264.mkv")
            s.wait_for(lambda: s.snapshot("home.preview.content") not in (None, "loading"), secs=20)
            shown, has_video = s.snapshot("home.preview.shown"), s.pg.evaluate("() => !!document.querySelector('video')")
            print(browser, "double-click h264.mkv: shown", shown, "video element", has_video, flush=True)
            time.sleep(1.5)
            s.shot("media-mkv-doubleclick-" + browser)
            if shown != "video" or not has_video:
                wrong.append(f"h264.mkv by double-click: shown as {shown!r}, video element {has_video}")
            s.key("Escape")
            s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10)
        s.shot("media-folder-" + browser)
    return rows, wrong


def table(results):
    browsers = list(results)
    lines = ["| File | Inside | Sent as | " + " | ".join(f"{b} | {b} canPlayType" for b in browsers) + " |", "|---|---|---|" + "---|---|" * len(browsers)]
    for name, what, _, mime, _ in SAMPLES:
        cells = []
        for b in browsers:
            r = results[b].get(name, {})
            cells += [r.get("result", "?") + (f" [{r['detail']}]" if r.get("detail") else ""), r.get("can", "")]
        lines.append(f"| {name} | {what} | {results[browsers[0]].get(name, {}).get('type', mime)} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browser", choices=["chromium", "firefox"], action="append")
    args = parser.parse_args()
    if not args.remote:
        if not shutil.which("ffmpeg"):
            sys.exit("ffmpeg is needed on this machine to make the sample files")
        with tempfile.TemporaryDirectory() as tmp:
            extra = make_samples(Path(tmp))
        print(f"{len(extra)} of {len(SAMPLES)} samples made", flush=True)
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/med-media-play", extra=extra, shots_to=str(Path.home() / ".cache/starbase-shots/med")))
    results, wrong = {}, []
    for browser in args.browser or ["chromium", "firefox"]:
        label = "chrome" if browser == "chromium" and os.environ.get("STARBASE_CHROME") else browser
        results[label], w = run(browser, args.testn, Path(__file__).resolve().parent)
        wrong += [f"{label}: {x}" for x in w]
    text = table(results)
    Path("shots/media-play.md").write_text(text + "\n")
    Path("shots/media-play.json").write_text(json.dumps(results, indent=1))
    played = sum(1 for r in results.values() for x in r.values() if x.get("result", "").startswith("plays"))
    print(text, f"\n{played} of {sum(len(r) for r in results.values())} file/browser pairs play", flush=True)
    if wrong or played == 0:
        sys.exit("FAIL (Starbase side):\n" + "\n".join(wrong or ["nothing played at all: the check itself is broken"]))
    print("PASS (the table above is the result)", flush=True)
