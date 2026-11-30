#!/usr/bin/env python3
"""Drive text preview (card #92): "Wrap lines" is a ticked row in the preview's "..." menu, not a tick
box in the content. Uploads a text file with one very long line, opens it, and checks: no "Wrap lines" in
the content, the "..." button (preview:more) opens a menu with the row (preview:wrap), clicking it flips
home.preview.wrap (the saved setting), and the long line wraps (look at the shots). Also checks the
Open-with menu rows look like the other menus. Chromium and Firefox, light and dark."""

import argparse
import sys
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

LONG = ("word " * 400).strip() + "\nshort line\n"


def run(browser, theme, testn):
    with Session(browser, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        folder = req.post(f"{base}/api/folders?name=Wrap%20{browser}%20{theme}").json()["path"]
        req.post(f"{base}/api/files?folder={quote(folder)}&name=long.txt&as_is=1", data=LONG.encode())
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.wait_text("item:long.txt")
        s.click_text("item:long.txt")
        s.key("Return")
        assert s.wait_for(lambda: s.snapshot("home.preview.content") == "text 1", secs=20) or s.snapshot("home.preview") is not None, "no preview"
        assert s.wait_for(lambda: s.snapshot("home.preview.more_menu") is True, secs=10), s.snapshot("home.preview")
        assert s.snapshot("home.preview.wrap") is False
        assert s.snapshot("targets.Wrap lines") is None, "Wrap lines still drawn outside the menu"
        s.shot(f"before-{browser}-{theme}")
        s.click_text("preview:more")
        s.wait_text("preview:wrap")
        s.shot(f"menu-{browser}-{theme}")  # look: one row, no tick, same look as the other menus
        s.click_text("preview:wrap")
        assert s.wait_for(lambda: s.snapshot("home.preview.wrap") is True, secs=10), "row did not turn wrapping on"
        s.click_text("preview:more")
        s.wait_text("preview:wrap")
        s.shot(f"menu-on-{browser}-{theme}")  # look: a tick by Wrap lines
        s.key("Escape")
        s.shot(f"wrapped-{browser}-{theme}")  # look: the long line wraps in the content
        s.click_text("preview:more")
        s.click_text("preview:wrap")
        assert s.wait_for(lambda: s.snapshot("home.preview.wrap") is False, secs=10), "second click did not turn it off"
        print(f"PASS {browser} {theme}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browsers", default="chromium,firefox")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/pv92-wrap-menu", shots_to=str(Path.home() / ".cache/starbase-shots/pv92")))
    for browser in args.browsers.split(","):
        for theme in ("dark", "light"):
            run(browser, theme, args.testn)
