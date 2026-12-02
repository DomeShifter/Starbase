#!/usr/bin/env python3
"""Real-input check of card 200: Drive and Photos draw ONE top bar, so Drive's search box sits exactly
where Photos' does: same x, y, width, height, starting at the content panel's left edge. Desktop, 1280
and 960 wide, Chromium + Firefox, dark.
Run:  testing/card200-top-bar-input.py TESTN [browsers] [widths, default 1280,960]   (ships itself to the browser box)
Before numbers from production (read-only, nothing is created):
      starbase-prod-check.py testing/card200-top-bar-input.py 0 --measure
Reads home.top (app, search [x, y, w, h], panel_edge); falls back to the targets "workspace:search",
"workspace:switch" (logo), "account:avatar" (centre + size) where home.top is missing (older builds).
 1. Drive (My files): search box x == panel_edge, h == 48. Shot c200-<browser>-<w>-drive.
 2. Photos (home:photos on): same. Shot c200-<browser>-<w>-photos.
 3. Drive and Photos search boxes equal (x, y, w, h within 1 px); logo and avatar in the same place.
 4. Smoke: click Drive's search box and type "a": its clear X appears, wheel-scroll
    the file list; back in Photos, type in its box.
Exit 1 on any FAIL (--measure only prints). Shots: c200-<browser>-<w>-*."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []
MEASURE = "--measure" in sys.argv


def check(ok, what):
    if MEASURE:
        print("INFO " + what, flush=True)
        return ok
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def snap(s, key):
    try:
        return s.snapshot(key) or {}
    except Exception:
        return {}


def box(s, name):
    """[x, y, w, h] of a test-hook target from its centre and size."""
    c, z = snap(s, "targets").get(name), snap(s, "target_sizes").get(name)
    if not (c and z):
        return None
    return [round(c[0] - z[0] / 2, 1), round(c[1] - z[1] / 2, 1), round(z[0], 1), round(z[1], 1)]


def bar(s):
    top = snap(s, "home.top")
    if not top:
        check(False, "test hook home.top missing (no silent pass)")
        top = {}
    return {"search": top.get("search"), "edge": top.get("panel_edge"),
            "logo": box(s, "workspace:switch"), "avatar": box(s, "account:avatar"), "app": top.get("app")}


def same_place(b, w, where, t, ref):
    """This Drive screen's search box sits where My files' did (and at the panel edge)."""
    check(t["app"] == "drive", f"{b} {w} {where}: top bar drawn by the shared bar as drive ({t['app']})")
    check(near(t["search"], ref["search"]), f"{b} {w} {where}: search {t['search']} == My files {ref['search']}")
    check(bool(t["search"]) and t["edge"] is not None and abs(t["search"][0] - t["edge"]) <= 1,
          f"{b} {w} {where}: search x {t['search'] and t['search'][0]} == panel edge {t['edge']}")


def items(s):
    return {k: v for k, v in snap(s, "targets").items() if k.startswith("item:")}


def near(a, b):
    return bool(a and b) and all(abs(x - y) <= 1 for x, y in zip(a, b))


def run(s, b, w):
    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
    s.open("drive"); time.sleep(2.5)
    d = bar(s); s.shot(f"c200-{b}-{w}-drive")
    print(f"DRIVE {b} {w}: {d}", flush=True)
    s.hook("home:photos", on=True); time.sleep(3)
    p = bar(s); s.shot(f"c200-{b}-{w}-photos")
    print(f"PHOTOS {b} {w}: {p}", flush=True)
    for app, t in (("drive", d), ("photos", p)):
        sb, edge = t["search"], t["edge"]
        check(bool(sb) and t["app"] == app, f"{b} {w} {app}: search box drawn by the shared bar ({t['app']})")
        check(bool(sb) and edge is not None and abs(sb[0] - edge) <= 1, f"{b} {w} {app}: search x {sb and sb[0]} == panel edge {edge}")
        check(bool(sb) and abs(sb[3] - 48) <= 1, f"{b} {w} {app}: search height {sb and sb[3]} == 48")
    check(near(d["search"], p["search"]), f"{b} {w}: Drive search {d['search']} == Photos search {p['search']}")
    check(near(d["logo"], p["logo"]), f"{b} {w}: logo Drive {d['logo']} == Photos {p['logo']}")
    check(near(d["avatar"], p["avatar"]), f"{b} {w}: avatar Drive {d['avatar']} == Photos {p['avatar']}")
    if MEASURE:
        return
    s.click_text("photo-search"); s.key("a"); time.sleep(1.5)
    check(bool(snap(s, "home.photos").get("searching")), f"{b} {w}: typing in Photos' search box searches")
    s.key("BackSpace"); time.sleep(1)
    s.hook("home:photos", on=False); time.sleep(2.5)
    s.click_text("drive:search"); s.key("a"); time.sleep(1.5)
    check("drive:search:clear" in snap(s, "targets"), f"{b} {w}: typing in Drive's search box shows its clear X")
    check(snap(s, "home.search") == "a", f"{b} {w}: Drive search text is 'a' ({snap(s, 'home.search')!r})")
    s.key("BackSpace"); time.sleep(1)
    check(s.snapshot("home.search") == "", f"{b} {w}: Backspace cleared Drive search ({snap(s, 'home.search')!r}, focus {snap(s, 'focus')!r})")
    # Wheel-scroll the file list (seeded with 30+ folders): the first row moves up.
    rows = items(s)
    check(len(rows) >= 10, f"{b} {w}: Drive lists {len(rows)} rows (need 10+, seed scroll-NN folders)")
    if rows:
        k = min(rows, key=lambda n: rows[n][1]); y0 = rows[k][1]
        s._at(d["search"][0] + 200 if d["search"] else w / 2, 450)
        for _ in range(4):
            subprocess.run(["xdotool", "click", "5"], check=True); time.sleep(0.2)
        time.sleep(1); y1 = (items(s).get(k) or [0, y0])[1]
        check(y1 < y0 - 20, f"{b} {w}: wheel scrolled the list ({k} y {y0} -> {y1})")
        s.shot(f"c200-{b}-{w}-scrolled")
    # + New opens its menu, the bar does not move.
    s.click_text("drive:menu:new"); time.sleep(1.2)
    check(bool(snap(s, "home.new").get("menu_open")), f"{b} {w}: + New opens its menu")
    s.shot(f"c200-{b}-{w}-new"); s.key("Escape"); time.sleep(1)
    check(not snap(s, "home.new").get("menu_open"), f"{b} {w}: Escape closes the + New menu")
    # Open a folder (real double-click), then Starred and Bin: the search box stays put.
    s.hook("home:folder", path="ada"); time.sleep(2)
    s._at(w / 2 + 100, 450)
    for _ in range(12):
        subprocess.run(["xdotool", "click", "4"], check=True); time.sleep(0.15)
    time.sleep(1.5)
    vis = {k: v for k, v in items(s).items() if k[5:] in ("Archive", "Budgets", "Photos") and 200 < v[1] < 700}
    check(bool(vis), f"{b} {w}: a folder row is visible after scrolling back up ({list(items(s))[:4]})")
    k = min(vis, key=lambda n: vis[n][1]) if vis else "item:Archive"
    s.double_click_text(k, settle=2.5)
    crumbs = snap(s, "home.crumbs") or []
    check(bool(crumbs) and crumbs[-1] == k[5:], f"{b} {w}: double-click opened {k[5:]} ({crumbs})")
    same_place(b, w, "folder", bar(s), d); s.shot(f"c200-{b}-{w}-folder")
    for where in ("starred", "bin"):
        s.hook("home:" + where); time.sleep(2.5)
        same_place(b, w, where, bar(s), d)
    s.shot(f"c200-{b}-{w}-bin")
    s.hook("home:folder", path="ada"); time.sleep(1.5)


def main():
    a = [x for x in sys.argv[1:] if x not in ("--remote", "--measure")]
    widths = [int(x) for x in next((x for x in a[1:] if x[0].isdigit()), "1280,960").split(",")]
    testn, browsers = int(a[0]), ([x for x in a[1:] if not x[0].isdigit()] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            for w in widths:
                run(s, b, w)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c200",
                                shots_to=os.path.expanduser("~/.cache/starbase-shots/" + os.environ.get("SHOTS", "b200"))))
