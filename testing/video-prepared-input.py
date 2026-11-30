#!/usr/bin/env python3
"""Drive preview + Photos viewer: a video the browser can't play is prepared on the server and then
played (cards #29/#30, step 4). The test server must have ffmpeg (see PR #264 for how).

Files (made here with ffmpeg):
  prep-mpeg4.mkv  MPEG-4 Part 2 in MKV (the app lists .mkv as video, not .avi), 20 s: no browser plays it -> "Preparing a playable copy… N%"
                  -> plays api/files/ID/playable/raw.
  prep-hevc.mkv   HEVC in MKV, 20 s: Chromium may play it as it is (then no card is fine); Firefox
                  can't -> preparing -> plays.
  prep-long.mkv   3 h 05 min at 1 frame a second (tiny): over 3 hours -> "This video is too long to
                  prepare (over 3 hours or 4 GB). Download to watch." with Download.

Real input: double-click each file in Drive, watch the card (snapshot home.preview.playable =
{state: preparing|ready|too_big|failed, progress}), check the player's src ends /playable/raw and
its time moves, Esc; open again -> plays the copy straight away (no card). Too long: click Download
(a download starts). Then the same in Photos (dark): open each tile, home.photos.viewer.playable.

Run: python3 -I testing/video-prepared-input.py --testn <n> [--browser chromium|firefox]
"""

import argparse
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

PREFIX = "prep-"
SRC = lambda secs, rate=15: ["-f", "lavfi", "-i", f"testsrc=duration={secs}:size=320x240:rate={rate}"]
FILES = {
    "mpeg4.mkv": SRC(20) + ["-c:v", "mpeg4"],
    "hevc.mkv": SRC(20) + ["-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", "yuv420p"],
    "long.mkv": ["-f", "lavfi", "-i", "color=c=0x3155c0:s=64x48:r=1:d=11100", "-c:v", "mpeg4", "-q:v", "31"],
}
PROBE = "() => { const e = document.querySelector('video'); return e ? {src: e.getAttribute('src'), err: e.error ? e.error.code : 0, t: e.currentTime} : null; }"


def make(out: Path) -> dict:
    files = {}
    for name, args in FILES.items():
        p = out / name
        r = subprocess.run(["ffmpeg", "-v", "error", "-y", *args, str(p)], capture_output=True)
        assert r.returncode == 0, f"ffmpeg {name}: {r.stderr[-300:]}"
        files[PREFIX + name] = p.read_bytes()
    pic = out / "ppic.png"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0xc05531:s=64x48", "-frames:v", "1", str(pic)], check=True)
    files["ppic.png"] = pic.read_bytes()
    return files


def follow(s, where, name, wrong, tag):
    """Waits for the card to end; checks the outcome for `name`. `where` = snapshot path."""
    short = name[len(PREFIX):]
    seen_progress = []

    def settled():
        p = s.snapshot(where + ".playable")
        if p and p.get("state") == "preparing":
            seen_progress.append(p.get("progress"))
            return False
        probe = s.pg.evaluate(PROBE)
        return (p and p.get("state") in ("too_big", "failed")) or (probe and probe["t"] > 0.5)

    ok = s.wait_for(settled, secs=240)
    p, probe = s.snapshot(where + ".playable"), s.pg.evaluate(PROBE)
    print(tag, name, "playable", p, "player", probe, "progress seen", seen_progress[:3], seen_progress[-1:], flush=True)
    if short == "long.mkv":
        if not p or p.get("state") != "too_big":
            wrong.append(f"{tag} {name}: expected too_big, got {p}")
            return
        tg = s.snapshot().get("targets") or {}
        if "playable_too_big" not in tg or "cant_play_download" not in tg or probe is not None:
            wrong.append(f"{tag} {name}: too-big card targets missing or player still on page")
        s.shot(f"prep-toobig-{tag}")
        with s.pg.expect_download(timeout=15000) as dl:
            s.click_text("cant_play_download")
        if not dl.value.suggested_filename.endswith("long.mkv"):
            wrong.append(f"{tag} {name}: downloaded as {dl.value.suggested_filename!r}")
        return
    if not ok:
        wrong.append(f"{tag} {name}: never played or ended (last {p}, player {probe})")
        return
    if short == "hevc.mkv" and p is None and probe and "/raw" in (probe["src"] or "") and not probe["err"]:
        print(tag, name, "plays as it is in this browser (no card needed)", flush=True)
        return
    if not probe or not (probe["src"] or "").endswith("/playable/raw") or probe["err"]:
        wrong.append(f"{tag} {name}: not playing the prepared copy: {probe}, {p}")
    s.shot(f"prep-plays-{short}-{tag}")


def run(browser, testn, here, theme):
    wrong = []
    tag = f"{browser}/{theme}"
    with Session(browser, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        folder = req.post(f"{base}/api/folders?name=Prepared%20{browser}%20{theme}%20{int(time.time())}").json()["path"]
        names = sorted(p.name for p in here.glob(PREFIX + "*"))
        assert names, "no sample files next to the script: start it without --remote"
        for n in names + ["ppic.png"]:
            req.post(f"{base}/api/files?folder={quote(folder)}&name={n}&as_is=1", data=(here / n).read_bytes())
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        for n in names:
            s.wait_text("item:" + n)
            s.double_click_text("item:" + n)
            assert s.wait_for(lambda: s.snapshot("home.preview.content") not in (None, "loading"), secs=20), "preview did not open " + n
            follow(s, "home.preview", n, wrong, "drive " + tag)
            s.key("Escape")
            s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10)
        # Second time: a ready copy plays at once, no card.
        n = PREFIX + "mpeg4.mkv"
        s.double_click_text("item:" + n)
        quick = s.wait_for(lambda: ((s.pg.evaluate(PROBE) or {}).get("t") or 0) > 0.3, secs=10)
        probe = s.pg.evaluate(PROBE)
        print(tag, "again", n, probe, s.snapshot("home.preview.playable"), flush=True)
        if not quick or not (probe["src"] or "").endswith("/playable/raw"):
            wrong.append(f"drive {tag}: second open did not play the copy straight away: {probe}")
        s.key("Escape")
        s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10)
        # Photos viewer (always dark): the same folder.
        s.hook("home:photos", on=True); time.sleep(2); s.hook("home:photos:enable"); time.sleep(5)
        if not s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= len(names) + 1, secs=120):
            wrong.append(f"photos {tag}: not indexed ({s.snapshot('home.photos.count')})")
            return wrong
        for i in range(len(names) + 1):
            s.click_text(f"photos:tile:{i}")
            assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is not None, secs=15), "viewer did not open"
            time.sleep(2)
            v = s.snapshot("home.photos.viewer") or {}
            name = v.get("name") or v.get("file") or f"tile{i}"
            if s.pg.evaluate(PROBE) is None and not v.get("cant_play"):
                print(tag, "photos tile", i, "picture", flush=True)
            else:
                guess = next((n for n in names if n in str(v)), name)
                follow(s, "home.photos.viewer", guess, wrong, "photos " + tag)
            s.key("Escape")
            s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10)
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
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/vid-prepared", extra=extra, shots_to=str(Path.home() / ".cache/starbase-shots/vid")))
    wrong = []
    for b in args.browser or ["chromium", "firefox"]:
        for th in args.theme or ["light", "dark"]:
            wrong += [f"{b}/{th}: {w}" for w in run(b, args.testn, Path(__file__).resolve().parent, th)]
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
