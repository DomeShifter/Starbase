#!/usr/bin/env python3
"""Card 249, real input (Chromium + Firefox, light): the app home pages (Docs, Sheets) follow the Sort menu.
Seeds 3 files per kind with distinct names and upload times, opens the kind page, picks every Sort option through the
real Sort menu and reads the row order from the target rects (y position).
Usage: card249_home_sort_input.py --testn N [--browsers chromium,firefox]
One-off: delete at merge (the unit test an_app_home_follows_the_sort_menu stays)."""
import argparse, sys, time
from pathlib import Path
from urllib.parse import quote
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session


def tg(s): return s.snapshot("targets") or {}


def order(s, st):
    t = tg(s)
    rows = [(v[1] if isinstance(v, (list, tuple)) else v, k) for k, v in t.items() if k.startswith("item:") and st in k]
    rows.sort()
    # Rows may be a grid: sort by (y, x) so a grid reads left-to-right, top-to-bottom.
    rows = sorted(((round(v[1]), round(v[0]), k) for k, v in t.items() if k.startswith("item:") and st in k))
    return [k.split(":", 1)[1].split(st)[0].replace("k", "") for _, _, k in rows]


def choose(s, label):
    s.click_text("Sort")
    assert s.wait_for(lambda: label in tg(s), secs=8), f"no {label!r} in the Sort menu"
    s.click_text(label)
    time.sleep(1)
    if label in tg(s):  # menu still open
        s.key("Escape"); time.sleep(0.5)


def run(s, br, ext, kind, tag):
    st = f"{br[:2]}{int(time.time())}"
    names = [f"k{n}{st}.{ext}" for n in ("Banana", "Cherry", "Apple")]  # upload order = oldest first
    for n in names:
        r = s.pg.request.post(f"{s.base}/api/files?folder=ada&name={quote(n)}&as_is=1", data=b"x")
        assert r.ok, (n, r.status)
        time.sleep(1.3)
    s.open("drive", path="/?test")
    s.hook("home:kind", kind=kind); time.sleep(2)
    assert s.wait_for(lambda: len(order(s, st)) == 3, secs=20), ("rows not shown", order(s, st), list(tg(s))[:12])
    cases = [("Name", "A–Z", ["Apple", "Banana", "Cherry"]), (None, "Z–A", ["Cherry", "Banana", "Apple"]),
             ("Date modified", "Newest first", ["Apple", "Cherry", "Banana"]), (None, "Oldest first", ["Banana", "Cherry", "Apple"])]
    for by, direction, want in cases:
        if by: choose(s, by)
        choose(s, direction)
        got = order(s, st)
        print(f"{tag} {by or ''} {direction}: {got}")
        assert got == want, f"{tag} {direction}: want {want}, got {got}"
    s.shot(f"sort-{tag}-{br}")
    # Smoke: click an item selects it, wheel scroll.
    s.click_text(next(k for k in tg(s) if k.startswith("item:") and st in k))
    assert s.wait_for(lambda: (s.snapshot("home") or {}).get("selected") == 1, secs=10), "click did not select"
    s.pg.mouse.move(600, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
    for n in names:
        s.pg.request.delete(f"{s.base}/api/files?folder=ada&name={quote(n)}")
    print("PASS", tag, br, flush=True)


def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--browsers", default="chromium,firefox")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    for br in a.browsers.split(","):
        with Session(br, testn=a.testn, outdir="shots", theme="light") as s:
            s.sign_in("ada")
            run(s, br, "docx", "doc", "docs")
            run(s, br, "xlsx", "sheet", "sheets")


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import os, starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/k249")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/k249-{os.getpid()}", pyname="p.py", shots_to=d))
