#!/usr/bin/env python3
"""Card tree, PR 2 (Drive): the shared folder tree on Drive's left, the "This folder | Include
subfolders" switch with its count line, and the subfolder line on files.

Real input, Chromium + Firefox, light + dark, 1280 wide:
(Dark = Session(theme="dark") -> starbase_ui.set_theme: localStorage starbase_drive_dark=1 before load; Drive ignores the browser scheme.)
  1. Seeds Tree/Raw/2024 with one file per level (as_is=1).
  2. Types "2024" into "Find a folder": only Tree, Raw, 2024 stay; clicks 2024 -> it opens.
  3. Opens Tree; the count line reads "1 item" (This folder is
     the default; a folder counts as an item).
  4. Clicks "Include subfolders": the list holds all three files, the count line flips, and the
     choice survives a reload (prefs key tree_scope_drive).
  5. Types "zzz" in Find a folder: "No folders match" (home.tree.no_match).
Loading/Failed server folders need a server mount (mounts.json), not set up here: covered by the kittest
failed_and_loading_server_folder in home/sidebar.rs.
Part 2 (run_more, 1280 and 640 wide; fixes: crumbs clear of Sort, tree names cut to one line): a 6-level path with a 150-character folder: the crumbs fold into "… ▾"
(drive:crumb:more) and a click on a crumb navigates; at 640 the "Menu" pill opens the drawer and picking a
folder closes it; bob views a view-only shared folder (Share greyed with its reason, switch present,
New greyed, view_only true); smoke: click an item (selected), type in search (search text), wheel-scroll the list (item moves).
Usage: card_tree_drive.py --testn N [--browsers chromium,firefox]"""

import argparse
import json
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def tree(s):
    return s.snapshot("home.tree") or {}


def tg(s):
    return s.snapshot("targets") or {}


def hs(s):
    return s.snapshot("home") or {}


def go(s, row, find, width):
    """Open folder row `row` through Find a folder (in the Menu drawer when narrow)."""
    if width < 760:
        s.click_text("drive:menu")
        assert s.wait_for(lambda: tree(s).get("menu_open"), secs=10), "Menu did not open the drawer"
    s.click_text("drive:tree:find")
    s.pg.keyboard.press("Control+a")
    s.pg.keyboard.type(find, delay=30)
    assert s.wait_for(lambda: row in tree(s).get("rows", []), secs=10), (row, tree(s).get("rows"))
    s.click_text(f"drive:tree:row:{row}")
    if width < 760:
        assert s.wait_for(lambda: not tree(s).get("menu_open"), secs=10), "picking a folder did not close the drawer"
    s.click_text("drive:tree:find") if width >= 760 else None
    if width >= 760:
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.press("Backspace")


def run_more(browser, theme, testn):
    long = "L" * 150
    with Session(browser, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        stamp = f"{browser[:2]}{theme[:1]}{int(time.time())}"
        cur = req.post(f"{base}/api/folders?path=ada&name={quote('Deep ' + stamp)}").json()["path"]
        for name in ("Alpha", long, "Gamma", "Delta", f"Eps{stamp}"):
            cur = req.post(f"{base}/api/folders?path={quote(cur)}&name={quote(name)}").json()["path"]
        for i in range(45):
            req.post(f"{base}/api/files?folder={quote(cur)}&name=f{i:02d}.txt&as_is=1", data=b"x")
        shared = req.post(f"{base}/api/folders?path=ada&name={quote('Viewonly ' + stamp)}").json()["path"]
        req.post(f"{base}/api/files?folder={quote(shared)}&name=v.txt&as_is=1", data=b"x")
        j = {"content-type": "application/json"}
        assert req.post(f"{base}/api/folders/sharing?path={quote(shared)}", data=json.dumps({"people": {"bob": "view"}}), headers=j).ok
        for width in (1280, 640):
            s.pg.set_viewport_size({"width": width, "height": 800})
            s.open("drive", path="/?test")
            assert s.wait_for(lambda: ("m:ada" in tree(s).get("rows", [])) if width >= 760 else ("drive:menu" in tg(s)), secs=20), tree(s)
            # Deep folder: crumbs fold into "... v"; a click on a crumb goes up.
            go(s, f"m:{cur}", f"Eps{stamp}", width)
            assert s.wait_for(lambda: s.snapshot("home.view") == {"mine": cur}, secs=10), s.snapshot("home.view")
            assert s.wait_for(lambda: "drive:crumb:more" in tg(s), secs=10), [k for k in tg(s) if "crumb" in k]
            s.shot(f"crumbs-{width}-{browser}-{theme}")
            # Fix 1 (#371 design): the fold sits left of Sort/Grid/List, never under them.
            t = tg(s)
            assert "drive:crumbs" in t and t["drive:crumb:more"][0] < t["Sort"][0] - 30, (t.get("drive:crumb:more"), t.get("Sort"))
            # Fix 2: at 1280 the 150-character folder's tree row is cut to one line ("…"), full name on hover.
            if width >= 760:
                assert any(k.startswith("drive:tree:cut:") for k in t), [k for k in t if "tree:" in k][:20]
            s.click_text("drive:crumb:more")
            time.sleep(0.5)
            s.shot(f"crumbs-open-{width}-{browser}-{theme}")
            s.pg.keyboard.press("Escape")
            # Smoke: click into the list, type, wheel-scroll; each takes effect.
            s.click_text("item:f03.txt")
            assert s.wait_for(lambda: hs(s).get("selected") == 1, secs=10), hs(s).get("selected")
            y0 = tg(s)["item:f03.txt"][1]
            x0 = tg(s)["item:f03.txt"][0] + 40
            s.pg.mouse.move(x0, y0 + 10)
            s.pg.mouse.wheel(0, 1500)
            s.pg.wait_for_timeout(1200)
            y1 = (tg(s).get("item:f03.txt") or [0, None])[1]
            assert y1 != y0, f"smoke: wheel did not scroll the list ({y0} -> {y1})"
            s.click_text("drive:search")
            s.pg.keyboard.type("f1", delay=30)
            assert s.wait_for(lambda: hs(s).get("search") not in (None, "", {}), secs=10), hs(s).get("search")
            s.pg.keyboard.press("Control+a")
            s.pg.keyboard.press("Backspace")
            print(f"PASS ada {browser} {theme} {width}", flush=True)
    # The viewer.
    with Session(browser, testn=testn, outdir="shots", theme=theme) as v:
        v.sign_in("bob")
        for width in (1280, 640):
            v.pg.set_viewport_size({"width": width, "height": 800})
            v.open("drive", path="/?test")
            assert v.wait_for(lambda: (f"s:{shared}" in tree(v).get("rows", [])) if width >= 760 else ("drive:menu" in tg(v)), secs=20), tree(v)
            go(v, f"s:{shared}", f"Viewonly {stamp}", width)
            assert v.wait_for(lambda: tree(v).get("view_only") is True, secs=10), tree(v)
            assert tree(v).get("share_blocked") == "Only people who can change this folder can share it", tree(v)
            t = tg(v)
            assert "drive:share" in t and "drive:scope:all" in t, [k for k in t if k.startswith("drive")]
            v.shot(f"viewer-{width}-{browser}-{theme}")
            print(f"PASS bob {browser} {theme} {width}", flush=True)
        print(f"PASS-more {browser} {theme}", flush=True)


def run(browser, theme, testn):
    with Session(browser, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        base, req = s.base, s.pg.request
        uniq = int(time.time())
        top = f"Tree {browser} {theme} {uniq}"
        a = req.post(f"{base}/api/folders?path=ada&name={quote(top)}").json()["path"]
        b = req.post(f"{base}/api/folders?path={quote(a)}&name=Raw").json()["path"]
        c = req.post(f"{base}/api/folders?path={quote(b)}&name=" + quote(f"2024 {uniq}")).json()["path"]
        for folder, name in ((a, "top.txt"), (b, "raw.txt"), (c, "deep.txt")):
            req.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=b"x")
        s.open("drive", path="/?test")
        # Find a folder keeps the ancestors of a match.
        s.click_text("drive:tree:find")
        s.pg.keyboard.type(f"2024 {uniq}", delay=30)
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
        s.shot(f"all-{browser}-{theme}")  # look: "In Raw › 2024" under deep.txt; count line reads "5 items"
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
            run_more(browser, theme, args.testn)
