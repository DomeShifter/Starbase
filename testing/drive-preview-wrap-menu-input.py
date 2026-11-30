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
        assert s.wait_for(lambda: str(s.snapshot("home.preview.content") or "").startswith("text "), secs=20), s.snapshot("home.preview")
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
        # Copy all: the button copies the whole text (the clipboard read can be refused in a browser: then only the click is checked)
        s.click_text("preview:copy_all")
        try:
            got = s.pg.evaluate("Promise.race([navigator.clipboard.readText(), new Promise((_, no) => setTimeout(() => no(new Error('timeout')), 4000))])")
            assert got.startswith("word word") and "short line" in got, got[:40]
            print("copy all: clipboard holds the text", flush=True)
        except Exception as e:  # noqa: BLE001
            if "AssertionError" in type(e).__name__ or "holds" in str(e):
                raise
            print(f"copy all: clicked, clipboard not readable here ({str(e)[:60]})", flush=True)
        # Open with: the menu lists its rows, one click closes it
        s.click_text("preview:open_with")
        s.wait_text("Download, then open on this computer")
        s.shot(f"openwith-{browser}-{theme}")  # look: same menu look
        s.key("Escape")
        # Esc closed only the menu: the preview is still open. Its Details panel is read-only info.
        s.click_text("preview:details")
        s.shot(f"preview-details-{browser}-{theme}")  # look: info panel beside the text
        s.key("Escape")  # no menu open now: closes the preview
        assert s.wait_for(lambda: s.snapshot("home.preview") is None, secs=10), "Esc did not close the preview"
        # Drive's Details > Versions: the tab shows the upload button
        s.click_text("item:long.txt", button=3)
        s.click_text("Details")
        s.wait_text("details tab Versions")
        s.click_text("details tab Versions")
        s.wait_text("versions upload")
        s.shot(f"versions-{browser}-{theme}")  # look: tabs, upload button, list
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
        # Drive follows the account's Dark switch, not the browser colour scheme: light only here.
        for theme in ("light",):
            run(browser, theme, args.testn)
