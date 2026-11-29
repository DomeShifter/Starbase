#!/usr/bin/env python3
"""Real input for shared albums (card #69 PR 2): the album Share dialog and "Shared with me".

ada (owner) makes an album, shares it with bob as Viewer; bob sees it under "Shared with me",
opens it, sees the pictures but no folder names and no Add/Share/Rename/Delete buttons; ada
removes bob; bob loses the album. Light and dark, Chromium and Firefox.

    python3 -I testing/seed.py --url <test server> --set dates     (seed ada's Photos first)
    python3 testing/photos-shared-albums-input.py --testn <n> [--browser chromium|firefox] [--theme light|dark]

NOT RUN YET by its author (build helper): the verify helper runs and fixes the click mechanics.
"""

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

ALBUM = "Shared trip"


def state(s):
    return dig(s.snapshot(), "home", "photos", "albums", default={}) or {}


def run(browser, testn, theme):
    out = f"shots/shared-albums-{browser}-{theme}"
    with Session(browser, testn=testn, outdir=out + "-ada", theme=theme) as s:
        s.sign_in("ada").open("photos")
        s.click_text("Albums")
        s.click_text("New album")
        s.key("Control+a")
        s.pg.keyboard.type(ALBUM)
        s.key("Enter")
        s.wait_text(ALBUM)
        s.click_text(ALBUM)
        s.click_text("Add photos")  # pick the first two pictures in the picker, then Add
        s.shot("1-add-photos")
        # Share dialog: Add people (bob) as Viewer, Add, Done.
        s.click_text("Share")
        s.wait_for(lambda: dig(state(s), "share", "loaded"))
        s.shot("2-share-dialog")
        s.click_text("Add")  # albumshare:add; the person picker defaults to the first other user
        s.click_text("Done")
        s.wait_for(lambda: ["bob", "viewer"] in (dig(state(s), "open", "members") or []))
        assert s.wait_text("Shared with 1 person")
    with Session(browser, testn=testn, outdir=out + "-bob", theme=theme) as b:
        b.sign_in("bob").open("photos")
        b.click_text("Albums")
        b.wait_text("Shared with me")
        sh = state(b).get("shared", [])
        assert any(c["name"] == ALBUM and c["role"] == "viewer" for c in sh), sh
        b.shot("3-shared-with-me")
        b.click_text(ALBUM)
        b.wait_text("You can view")
        snap = b.snapshot()
        pics = dig(snap, "home", "photos", "pics", default=[]) or []
        assert all(not p.get("folder") for p in pics), "a guest saw a folder name"
        for gone in ("Add photos", "Share", "Rename", "Delete album"):
            assert gone not in b.pg.content(), f"Viewer sees {gone}"
        b.shot("4-viewer-album")
    with Session(browser, testn=testn, outdir=out + "-ada2", theme=theme) as s:
        s.sign_in("ada").open("photos")
        s.click_text("Albums")
        s.click_text(ALBUM)
        s.click_text("Share")
        # bob's role list (select:albumshare_role_bob) -> Remove access -> Done
        s.click_text("Viewer")
        s.click_text("Remove access")
        s.click_text("Done")
    with Session(browser, testn=testn, outdir=out + "-bob2", theme=theme) as b:
        b.sign_in("bob").open("photos")
        b.click_text("Albums")
        b.wait_for(lambda: not any(c["name"] == ALBUM for c in state(b).get("shared", [])))
        b.shot("5-gone")
    print(f"PASS {browser} {theme}")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--theme", default="light")
    a = ap.parse_args()
    run(a.browser, a.testn, a.theme)
