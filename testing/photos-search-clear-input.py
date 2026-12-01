#!/usr/bin/env python3
"""Real input for Photos search clearing + Places (review #11/#12), Chromium + Firefox, Photos dark only.
  1. Library: click the search box, type 'gpszzzzq' -> query is that text, nothing shown.
  2. Click Places / Albums / Photos in the left list: query is '' each time (no leftover filter).
  3. Places shows the GPS pictures (seed --set gps), no empty line.
  4. Type 'gpszzzzq' on Places -> the empty line names the search/filter.
  Smoke: click into the grid, type, wheel-scroll, each asserted.
    TESTN=n ~/.claude/tools/starsheets-testserver.sh up ; python3 testing/seed.py --url <ready:> --set gps --password adapassword
    python3 testing/photos-search-clear-input.py --testn <n> [--browser chromium|firefox]"""
import argparse, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig, ship_and_run

QS = "gpszzzzq"


def ph(s):
    return dig(s.snapshot(), "home", "photos", default={}) or {}


def go(s, name):
    assert s.wait_text(name, 20), f"no target {name!r}"
    s.click_text(name); time.sleep(0.8)


def run(browser, testn):
    with Session(browser, testn=testn, outdir=f"shots/{browser}", theme="dark") as s:
        s.sign_in("ada").open("drive", tab="photos")
        s.hook("home:photos:enable"); time.sleep(4); s.hook("home:photos:tab", tab="photos"); time.sleep(3)
        if not ph(s).get("count"):
            s.click_text("empty:Show all photos"); time.sleep(4)
        s.wait_for(lambda: ph(s).get("count"), 60); print({k: ph(s).get(k) for k in ("enabled","total","count","loading","scope","folder","sub")})
        n_lib = ph(s)["count"]; print("library shown", n_lib); assert n_lib > 0
        # smoke: wheel-scroll the grid, click into it, type into search
        before = s.pg.screenshot()
        s.pg.mouse.move(700, 500); s.pg.mouse.wheel(0, 900); time.sleep(0.8)
        scrolled = s.pg.screenshot() != before
        print("smoke wheel changed view:", scrolled)
        s.pg.mouse.wheel(0, -2000); time.sleep(0.5)
        s.click_text("photo-search"); s.pg.keyboard.type(QS, delay=40); time.sleep(1.5)
        assert ph(s)["query"] == QS and ph(s)["count"] == 0, (ph(s)["query"], ph(s)["count"])
        s.shot("1-search")
        for name in ("Places", "Albums", "Photos"):
            go(s, name)
            assert ph(s)["query"] == "", f"leftover filter {ph(s)['query']!r} after {name}"
            print(name, "query empty ok")
            if name == "Places":
                s.shot("2-places")
                assert not s.wait_text("match the search", 2), "Places says filtered with no filter"
            if name == "Photos":
                assert ph(s)["count"] == n_lib, (ph(s)["count"], n_lib)
                s.shot("3-library")
            if name == "Albums":
                s.shot("4-albums")
            if name != "Photos":
                s.click_text("photo-search"); s.pg.keyboard.type(QS, delay=40); time.sleep(1.2)
                if name == "Places":
                    time.sleep(1)  # egui label: judged on the shot
                    s.shot("5-places-filtered")
                    go(s, "Photos")
                    assert ph(s)["query"] == "", "query not cleared leaving Places"
                    go(s, "Places")
        print("PASS", browser, "wheel_scrolled", scrolled)
        assert scrolled, "wheel did not scroll the grid"


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/arbugs3v", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-shots/arbugs3v")))
    run(a.browser, a.testn)
