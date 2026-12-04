#!/usr/bin/env python3
"""Cards 229 + 230, real input (Chromium + Firefox): the folder tree's right-click menu (Star, Rename)
and dropping a file on a tree folder, in Drive and in Photos.
Seed Photos first: ~/.cache/starbase-venv/bin/python testing/seed.py --url <URL> --password adapassword --set dates
Usage: card229_tree_menu_input.py --testn N [--browsers chromium,firefox]
Keep at merge: extend into the kept journey suite."""
import argparse, json, sys, time
from pathlib import Path
from urllib.parse import quote
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session


def hs(s): return s.snapshot("home") or {}
def tg(s): return s.snapshot("targets") or {}
def tree(s): return s.snapshot("home.tree") or {}
def menu(s): return [m["label"] for m in (hs(s).get("menu") or [])]


def pick(s, label):
    row = next((m for m in hs(s)["menu"] if m["label"] == label), None)
    assert row, f"no {label!r} in menu {menu(s)}"
    x0, y0, x1, y1 = row["rect"]
    s.click_xy((x0 + x1) / 2, (y0 + y1) / 2)


def right(s, target):
    s.click_text(target, button=3)
    assert s.wait_for(lambda: bool(menu(s)), secs=10), f"no menu after right-click on {target}"


def drive(s, br):
    s.sign_in("ada")
    base, req = s.base, s.pg.request
    st = f"{br[:2]}{int(time.time())}"
    mk = lambda path, name: req.post(f"{base}/api/folders?path={quote(path)}&name={quote(name)}").json()["path"]
    a, b = mk("ada", "Src" + st), mk("ada", "Dst" + st)
    assert req.post(f"{base}/api/files?folder={quote(a)}&name=drag{st}.txt&as_is=1", data=b"x").ok
    s.open("drive", path="/?test")
    assert s.wait_for(lambda: f"m:{b}" in tree(s).get("rows", []), secs=20), tree(s).get("rows")
    row = f"drive:tree:row:m:{b}"
    # Right-click: menu has Star + Rename.
    right(s, row)
    m = menu(s); print("drive menu:", m)
    assert ("Star" in m or "Remove star" in m) and "Rename" in m, m
    was_starred = "Remove star" in m
    s.shot(f"drive-menu-{br}")
    pick(s, "Star")
    time.sleep(1)
    right(s, row)
    m = menu(s); assert any(x in m for x in ("Remove star", "Unstar")), ("after Star", m)
    s.key("Escape")
    # Rename in place.
    right(s, row); pick(s, "Rename")
    assert s.wait_for(lambda: f"drive:tree:rename" in tg(s), secs=10), "no rename box"
    s.shot(f"drive-rename-{br}")
    s.pg.keyboard.press("Control+a"); s.pg.keyboard.type("Renamed" + st, delay=30); s.pg.keyboard.press("Enter")
    assert s.wait_for(lambda: any(("Renamed" + st) == l for l in tree(s).get("labels", [])), secs=15), tree(s).get("labels")
    # Drop: drag the file onto the renamed folder row.
    time.sleep(1.5)
    for _try in range(3):
        s.click_text(f"drive:tree:row:m:{a}")
        if s.wait_for(lambda: f"item:drag{st}.txt" in tg(s), secs=6): break
    else:
        s.shot(f"drive-notlisted-{br}")
        raise AssertionError(("file not listed", tree(s), [k for k in tg(s) if k.startswith("item:")][:5]))
    nb = f"m:ada/Renamed{st}"; assert nb in tree(s)["rows"], tree(s)["rows"]
    src, dst = tg(s)[f"item:drag{st}.txt"], tg(s)[f"drive:tree:row:{nb}"]
    s.pg.mouse.move(*src); s.pg.mouse.down(); s.pg.mouse.move(*dst, steps=20); time.sleep(0.4)
    s.shot(f"drive-drag-{br}"); s.pg.mouse.up()
    nbp = nb[2:]
    ok = s.wait_for(lambda: any(f["name"] == f"drag{st}.txt" and f["folder"] == nbp for f in req.get(f"{base}/api/files").json().get("files", [])), secs=15)
    assert ok, "file did not move into the folder"
    # Smoke: click an item, type in search, wheel scroll.
    s.click_text(f"drive:tree:row:{nb}")
    assert s.wait_for(lambda: f"item:drag{st}.txt" in tg(s), secs=15)
    s.click_text(f"item:drag{st}.txt"); assert s.wait_for(lambda: hs(s).get("selected") == 1, secs=10), "click did not select"
    s.click_text("drive:search")
    s.pg.keyboard.type("zz", delay=30)
    assert s.wait_for(lambda: "zz" in str(s.snapshot("home.search") or ""), secs=8), "typing had no effect"
    s.pg.mouse.move(600, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
    print("DRIVE PASS", br, flush=True)


def photos(s, br):
    s.pg.request.put(f"{s.base}/api/library-roots", data=json.dumps({"my_files": None, "photos": {"folder": "seed-dates"}}), headers={"Content-Type": "application/json"})
    s.open("drive", tab="photos"); time.sleep(4)
    pt = lambda: ((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}
    assert s.wait_for(lambda: len(pt().get("rows", [])) > 1, secs=30), ("no photo tree rows (seed first)", pt())
    for tgl in [k for k in tg(s) if k.startswith("photos:tree:toggle:")][:1]:  # open My files so its folders show
        s.click_text(tgl); time.sleep(1.5)
    rows = [r for r in pt()["rows"] if f"photos:tree:row:{r}" in tg(s)]
    assert rows, "no visible photo tree rows"
    print("photos rows:", rows)
    folder_rows = [x for x in rows if x not in ("e:", "e") and ("/" in x or x.startswith("e:"))]
    assert folder_rows, ("no folder row in the Photos tree", rows)
    r = folder_rows[-1]; print("photos row:", r)
    right(s, f"photos:tree:row:{r}")
    m = menu(s); print("photos menu:", m)
    assert ("Star" in m or "Remove star" in m) and "Rename" in m, m
    was_starred = "Remove star" in m
    s.shot(f"photos-menu-{br}")
    pick(s, "Rename")
    assert s.wait_for(lambda: "photos:tree:rename" in tg(s), secs=10), "no rename box in Photos"
    s.shot(f"photos-rename-{br}")
    s.pg.keyboard.press("Escape"); time.sleep(0.5)
    assert "photos:tree:rename" not in tg(s), "Escape did not leave the rename"
    first, flipped = ("Remove star", "Star") if was_starred else ("Star", "Remove star")
    right(s, f"photos:tree:row:{r}"); pick(s, first); time.sleep(1)
    right(s, f"photos:tree:row:{r}"); m = menu(s); assert flipped in m, ("photos after " + first, m)
    if not was_starred:  # leave the seeded folder as found
        pick(s, flipped); time.sleep(1)
    else:
        s.key("Escape")
    print("PHOTOS PASS", br, flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--browsers", default="chromium,firefox")
    a = ap.parse_args()
    for br in a.browsers.split(","):
        with Session(br, testn=a.testn, outdir="shots", theme="dark") as s:
            try:
                drive(s, br); photos(s, br)
            finally:  # leave no test folders behind: a long tree scrolls the rows off screen for the next run
                for f in ("Src", "Renamed", "Dst"):
                    for fo in (s.pg.request.get(f"{s.base}/api/files").json().get("folders") or []):
                        if isinstance(fo, str) and fo.startswith(f"ada/{f}{br[:2]}"):
                            s.pg.request.delete(f"{s.base}/api/folders?path={quote(fo)}")
