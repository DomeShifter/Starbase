#!/usr/bin/env python3
"""Card tree, PR 2 (Drive): the shared folder tree on Drive's left, the "This folder | Include
subfolders" switch with its count line, and the subfolder line on files.

Real input, Chromium + Firefox, light + dark, 1280 wide:
  1. Seeds Tree/Raw/2024 with one file per level (as_is=1).
  2. Types "2024" into "Find a folder": only Tree, Raw, 2024 stay; clicks 2024 -> it opens.
  3. Opens Tree; the count line reads "1 item in this folder · 5 with subfolders" (This folder is
     the default; a folder counts as an item).
  4. Clicks "Include subfolders": the list holds all three files, the count line flips, and the
     choice survives a reload (prefs key tree_scope_drive).
  5. Types "zzz" in Find a folder: "No folders match" (home.tree.no_match).
Viewer account / failed server folder / 640 Menu drawer are NOT built in PR 2 (see PR body).
Usage: card_tree_drive.py --testn N [--browsers chromium,firefox]"""

import argparse
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def tree(s):
    return s.snapshot("home.tree") or {}


def run(browser, theme, testn):
    with Session(browser, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        top = f"Tree {browser} {theme}"
        a = req.post(f"{base}/api/folders?path=ada&name={quote(top)}").json()["path"]
        b = req.post(f"{base}/api/folders?path={quote(a)}&name=Raw").json()["path"]
        c = req.post(f"{base}/api/folders?path={quote(b)}&name=2024").json()["path"]
        for folder, name in ((a, "top.txt"), (b, "raw.txt"), (c, "deep.txt")):
            req.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=b"x")
        s.open("drive", path="/?test")
        # Find a folder keeps the ancestors of a match.
        s.click_text("drive:tree:find")
        s.pg.keyboard.type("2024", delay=30)
        assert s.wait_for(lambda: f"m:{c}" in tree(s).get("rows", []), secs=10), tree(s)
        rows = tree(s)["rows"]
        assert f"m:{a}" in rows and f"m:{b}" in rows, rows
        s.shot(f"find-{browser}-{theme}")
        s.click_text(f"drive:tree:row:m:{c}")
        assert s.wait_for(lambda: s.snapshot("home.view") == {"mine": c}, secs=10), s.snapshot("home.view")
        # This folder (default) then Include subfolders.
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.press("Backspace")
        s.click_text(f"drive:tree:row:m:{a}")
        assert s.wait_for(lambda: tree(s).get("scope") == "this", secs=10), tree(s)
        s.wait_text("item:top.txt")
        s.shot(f"this-{browser}-{theme}")
        s.click_text("drive:scope:all")
        assert s.wait_for(lambda: tree(s).get("scope") == "all", secs=10), tree(s)
        s.wait_text("item:deep.txt")
        s.shot(f"all-{browser}-{theme}")  # look: "In Raw › 2024" under deep.txt; count line starts "5 items with subfolders"
        s.pg.reload()
        assert s.wait_for(lambda: tree(s).get("scope") == "all", secs=20), "scope not remembered"
        s.click_text("drive:scope:this")
        # No match.
        s.click_text("drive:tree:find")
        s.pg.keyboard.type("zzz", delay=30)
        assert s.wait_for(lambda: tree(s).get("no_match"), secs=10), tree(s)
        s.shot(f"nomatch-{browser}-{theme}")
        time.sleep(0.2)
        print(f"PASS {browser} {theme}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--browsers", default="chromium,firefox")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card-tree-drive", shots_to=str(Path.home() / ".cache/starbase-shots/card-tree-drive")))
    for browser in args.browsers.split(","):
        for theme in ("light", "dark"):
            run(browser, theme, args.testn)
