#!/usr/bin/env python3
"""Real input for card #24 PR 1: with the default single root (no list = `main`), Drive and Photos still open
and list ada's files and photos, in Chromium and Firefox. Run testing/library-paths-api.py first (it seeds
photos and puts ada back on her whole space). Prints list sizes from the hook snapshot per browser."""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def sizes(d, pre=""):
    out = {}
    if isinstance(d, dict):
        for k, v in d.items():
            if isinstance(v, list):
                out[pre + k] = len(v)
            elif isinstance(v, dict) and pre.count(".") < 2:
                out.update(sizes(v, pre + k + "."))
    return out


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        time.sleep(3)
        drive = {k: n for k, n in sizes(s.snapshot("home") or {}).items() if n}
        print(browser, "drive", drive)
        s.shot(f"{browser}-drive")
        s.open("drive", tab="photos")
        time.sleep(5)
        photos = {k: n for k, n in sizes(s.snapshot("home.photos") or {}).items() if n}
        print(browser, "photos", photos)
        s.shot(f"{browser}-photos")
        # A pass must compare something: an empty list is a fail, not a pass.
        return bool(drive) and bool(photos)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots/library-paths")
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-library-paths-browser", env="set -o pipefail &&", shots_to=shots))
    ok = [check(browser, args.testn) for browser in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL: an empty Drive or Photos list")
    sys.exit(0 if all(ok) else 1)
