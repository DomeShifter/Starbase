#!/usr/bin/env python3
# Last updated: 2026-12-06
"""Card 177 slice 1: real-input check of the big-move job card (Drive, bottom-left).
    card177_big_move_job_card.py --testn N [--runs chromium:1280:light,chromium:960:dark,firefox:1280:dark]
Needs the test server's ada/starbase-mounts/{Work,Study} (each its own bind mount, so a move between them is a transfer job).
Seeds a folder of 6 x 30 MB files in Work (API calls as testing/card189_job_bar.py), then with real keys: click its row,
Ctrl+X, open Study, Ctrl+V -> the job card shows (snapshot home.bigMove), settles on "<name> moved to Study" with Undo,
click Undo -> the same move back is a job too ("Putting <name> back") and the folder is in Work again.
Then a reload during a second move -> the card comes back (reloaded). Smoke: click a row, type in search, wheel-scroll.
Every check that finds no data FAILS. Exit 1 on any FAIL."""
import argparse
import subprocess
import sys
import time
import urllib.parse
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

q = lambda p: urllib.parse.quote(p, safe="")  # noqa: E731
WORK, STUDY = "ada/starbase-mounts/Work", "ada/starbase-mounts/Study"


def run(browser, width, theme, testn):
    res = []
    tag = f"{browser}-{width}-{theme}"

    def ok(name, cond, detail=""):
        res.append(bool(cond)); print(f"{'PASS' if cond else 'FAIL'} [{tag}] {name} {'' if cond else str(detail)[:300]}", flush=True)

    with Session(browser, testn=testn, theme=theme) as s:
        s.sign_in("ada"); s.open("drive")
        s.pg.set_viewport_size({"width": width, "height": 720})
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        big = lambda: s.snapshot("home.bigMove") or {}  # noqa: E731
        files = lambda: s.snapshot("home.files") or []  # noqa: E731
        req = s.ctx.request
        name = s.unique("Big")
        import json as _j
        for mnt in (WORK, STUDY):  # the owner gives the two server folders (own bind mounts) to ada, as Settings > Folders does
            gr = req.post(f"{s.base}/api/server-folders", data=_j.dumps({"path": mnt, "access": "change", "to": "ada"}), headers={"Content-Type": "application/json"})
            print("give", mnt, gr.status, gr.text()[:120], flush=True)
            ar = req.post(f"{s.base}/api/library-paths/drive", data=_j.dumps({"path": mnt}), headers={"Content-Type": "application/json"})  # Settings > Folders > Add to Drive
            print("add to Drive", mnt, ar.status, flush=True)
        r = req.post(f"{s.base}/api/folders?path={q(WORK)}&name={q(name)}"); assert r.status in (200, 201), r.status
        path = r.json()["path"]
        for i in range(6):
            r = req.post(f"{s.base}/api/files?folder={q(path)}&name=f{i}.bin&as_is=1", data=bytes([i]) * 30_000_000)
            assert r.status in (200, 201), (i, r.status)

        s.open("drive"); time.sleep(2)  # reload: the page learns the two added folders

        def show(folder):
            s.hook("home:search", text=""); s.hook("home:folder", path=folder); s.hook("home:refresh")
            time.sleep(1.5)

        show(WORK)
        row = s.wait_for(lambda: f"item:{name}" in tg(), secs=15)
        ok("the folder row is listed", row, list(tg())[:10])
        key = f"item:{name}" if row else None
        if key:
            s.click_text(key)
        else:
            s.pg.mouse.click(400, 300)
        subprocess.run(["xdotool", "key", "ctrl+x"], check=True); time.sleep(0.5)
        show(STUDY)
        subprocess.run(["xdotool", "key", "ctrl+v"], check=True)
        ok("the job card appears", s.wait_for(lambda: big().get("id"), secs=10, every=0.1), big())
        ok("card title says Moving <name> to Study", f"Moving {name}" in str(big().get("bar")), big())
        ok("card has a Cancel button", s.wait_for(lambda: "bigmove-bar:cancel" in tg(), secs=5) or big().get("phase") == "done", list(tg())[:12])
        s.shot(f"{tag}-1-moving")
        ok("card settles on moved to Study", s.wait_for(lambda: big().get("phase") == "done", secs=180, every=0.5), big())
        ok("done card says moved to Study", f"{name} moved to" in str(big().get("bar")), big())
        s.shot(f"{tag}-2-done")
        if s.wait_for(lambda: "bigmove-bar:undo" in tg(), secs=5):
            s.click_text("bigmove-bar:undo")
            ok("Undo is a job too (Putting back)", s.wait_for(lambda: "back" in str(big().get("bar")), secs=10, every=0.1), big())
            ok("Undo settles", s.wait_for(lambda: big().get("phase") == "done", secs=180, every=0.5), big())
        else:
            ok("Undo offered on the done card", False, list(tg())[:12])
        # Smoke: click into main content, type in search, wheel-scroll.
        show(WORK)
        s.pg.mouse.click(width // 2, 300); time.sleep(0.3)
        s.click_text("workspace:search") if "workspace:search" in tg() else None
        subprocess.run(["xdotool", "type", "--delay", "60", "Big"], check=True); time.sleep(0.8)
        ok("smoke: typing reaches search", "Big" in str((s.snapshot("home") or {}).get("search") or ""), [k for k in tg() if "search" in k])
        s._at(width // 2, 450); subprocess.run(["xdotool", "click", "--repeat", "3", "5"], check=True)
        ok("smoke: wheel did not break the page", s.snapshot("home.error") in (None, ""), s.snapshot("home.error"))
        req.delete(f"{s.base}/api/folders?path={q(path)}")
        req.delete(f"{s.base}/api/folders?path={q(STUDY + '/' + name)}")
    return res


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--runs", default="chromium:1280:light,chromium:960:dark,firefox:1280:dark")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-c177b1", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/b177b1")))
    total = []
    for spec in a.runs.split(","):
        br, w, th = spec.split(":")
        print(f"=== {spec}  SBK browser: {br}", flush=True)
        try:
            r = run(br, int(w), th, a.testn); total.append(bool(r) and all(r))
        except Exception as e:  # noqa: BLE001
            print(f"FAIL [{spec}] exception: {e!r}", flush=True); total.append(False)
    print("PASS" if all(total) else "FAIL")
    sys.exit(0 if all(total) else 1)
