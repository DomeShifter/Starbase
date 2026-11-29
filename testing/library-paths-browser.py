#!/usr/bin/env python3
"""Real input for card #24 PR 1: with the default single root (no list = `main`), Drive and Photos still open
and list ada's files and photos, in Chromium and Firefox (see check()). Run testing/library-paths-api.py first (it seeds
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


FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json()];
}"""


def check(browser, testn):
    """Two states. Default root (the whole space): same as before this change, Drive lists the files and Photos
    offers "Show this folder as photos?" because the space itself is not a photo folder. Then choose the Photos
    folder the old way (PUT api/library-roots): Photos must show exactly the photos the API lists for it."""
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        time.sleep(3)
        drive = {k: n for k, n in sizes(s.snapshot("home") or {}).items() if n}
        print(browser, "drive", drive)
        s.shot(f"{browser}-drive")
        s.open("drive", tab="photos")
        time.sleep(5)
        s.wait_text("Show this folder as photos?")
        s.shot(f"{browser}-photos-default")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        before = call("GET", "api/library-roots", None)[1]["selected"]
        try:
            assert call("PUT", "api/library-roots", {"my_files": None, "photos": {"folder": "Photos"}})[0] == 200
            want = len(call("GET", "api/photos?folder=ada/Photos", None)[1]["photos"])
            s.open("drive", tab="photos")
            time.sleep(6)
            photos = {k: n for k, n in sizes(s.snapshot("home.photos") or {}).items() if n}
            print(browser, "photos", photos, "API says", want)
            s.shot(f"{browser}-photos-folder")
        finally:
            assert call("PUT", "api/library-roots", before)[0] == 200
        # A pass must compare something: no files, no photos or a different count is a fail.
        return bool(drive) and want > 0 and photos.get("items") == want


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots/library-paths")
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-library-paths-browser", env="set -o pipefail &&", shots_to=shots))
    ok = [check(browser, args.testn) for browser in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL: Drive empty, or Photos does not show the folder's photos")
    sys.exit(0 if all(ok) else 1)
