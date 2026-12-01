#!/usr/bin/env python3
"""Photos folder picker, dark theme, 640 px wide window, very long folder name (cards 145/146).
Run: python3 testing/photos-mount-folder-narrow.py --testn N. Needs the Media mount of photos-mount-folder-input.py plus a
folder named "A very long folder name ..." under Media/Images."""
import argparse, os, sys, time
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

P = "settings:folders:photos"


def check(browser, testn):
    fails = []
    with Session(browser, testn=testn) as s:
        s.sign_in("ada"); s.open("drive")
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        s.pg.set_viewport_size({"width": 640, "height": 700}); time.sleep(1)
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=8)
        s.click_text("appearance:now"); time.sleep(1)
        s.click_text("tab:Folders"); s.pg.mouse.move(320, 400); s.pg.mouse.wheel(0, 600); time.sleep(1); s.click_text(f"{P}:add")
        assert s.wait_for(lambda: tg(f"{P}:use"), secs=10)
        s.shot(f"{browser}-n-open")
        ed = (s.snapshot("account.folders") or {}).get("editor") or {}
        r = (s.snapshot("targets") or {})
        for n in (f"{P}:use", f"{P}:cancel"):
            x, y = r.get(n, (-1, -1))
            ok = 0 <= x <= 640 and 0 <= y <= 700
            print(("PASS " if ok else "FAIL ") + f"[{browser}] {n} inside 640x700 window at {x},{y}", flush=True)
            if not ok: fails.append(n)
    return not fails


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-narrow", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/pk146n")))
    res = [check(b, a.testn) for b in ("chromium", "firefox")]
    sys.exit(0 if all(res) else 1)
