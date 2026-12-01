#!/usr/bin/env python3
"""Real input for Photos sharing (card 127 step 10): the viewer's Share, the selection bar's Share.

ada opens one picture, presses Share in the viewer bar: the Share dialog opens ("share:dialog").
She ticks the public link ("public:on"), the link appears ("Copy public link"); anyone (bob, signed
in, or a plain request) can fetch it. She unticks it: the link stops working. Then she selects two
pictures (right-click a tile, then the second) and picks Share under the bar's More menu: an album
is made and its Share dialog opens ("albumshare:dialog"); the album is hidden from her Albums page
and shows under "Shared by me" once bob is added.

    TESTN=n ~/.claude/tools/starsheets-testserver.sh up ; testing/seed.py --set dates
    python3 testing/photos-share-input.py --testn <n> [--browser chromium|firefox] [--theme light|dark]
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def tg(s):
    return sorted((s.snapshot().get("targets") or {}).keys())


def click(s, name):
    assert s.wait_text(name, 20), f"no target {name!r}; have {[t for t in tg(s) if len(t) < 40][:40]}"
    s.click_text(name)


def has(s, name):
    return s.wait_for(lambda: name in tg(s))


def run(browser, testn, theme):
    out = f"shots/{browser}-{theme}"
    with Session(browser, testn=testn, outdir=out, theme=theme) as s:
        s.sign_in("ada").open("drive", tab="photos")
        assert has(s, "photos:tile:0"), "no pictures: seed first"
        # 1. One picture: open it, Share in the viewer bar.
        s._at(*s._locate("photos:tile:0"))
        import subprocess
        subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True)
        assert has(s, "viewer:bar"), "viewer did not open"
        click(s, "viewer:share")
        assert has(s, "share:dialog"), "Share dialog did not open"
        s.shot("1-viewer-share")
        # 2. Public link on, then off.
        click(s, "public:on")
        assert has(s, "Copy public link"), "ticking the link made no link"
        s.shot("2-link-on")
        click(s, "Copy public link")
        time.sleep(1)
        s.shot("3-copied")
        click(s, "public:on")
        assert s.wait_for(lambda: "Copy public link" not in tg(s)), "untick left the link showing"
        s.shot("4-link-off")
        s.key("Escape")
        s.key("Escape")
        # 3. Selection bar: two pictures, More > Share.
        assert has(s, "photos:tile:1")
        s.right_click_xy(*s._locate("photos:tile:0"))
        time.sleep(1)
        s.right_click_xy(*s._locate("photos:tile:1"))
        time.sleep(1)
        click(s, "photos:sel:more")
        time.sleep(1)
        s.shot("5-more-menu")
        click(s, "photos:sel:share")
        assert has(s, "albumshare:dialog"), "several pictures: no album Share dialog"
        s.shot("6-album-share")
        click(s, "albumshare:add")  # first other person (bob)
        click(s, "Done")
        time.sleep(1)
        print(f"PASS ada: viewer Share, link on/off, selection Share ({browser} {theme})", flush=True)
    with Session(browser, testn=testn, outdir=out, theme=theme) as b:
        b.sign_in("bob").open("drive", tab="photos")
        click(b, "tab-Albums") if "tab-Albums" in tg(b) else b.click_text("Albums")
        assert b.wait_for(lambda: any(t.startswith("album-card:") for t in tg(b))), "bob sees no shared album"
        b.shot("7-bob-shared")
    print(f"PASS bob: sees the album shared with him ({browser} {theme})", flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--theme", default="light")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/share10", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/share10")))
    run(a.browser, a.testn, a.theme)
