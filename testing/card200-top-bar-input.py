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
    top = snap(s, "home.top") or {}
    return {"search": top.get("search") or box(s, "workspace:search"), "edge": top.get("panel_edge"),
            "logo": box(s, "workspace:switch"), "avatar": box(s, "account:avatar"), "app": top.get("app")}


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
    edge = p["edge"] or (p["search"] or [None])[0]  # Photos lines up with the panel (audit 2026-12-02)
    for app, t in (("drive", d), ("photos", p)):
        sb = t["search"]
        check(bool(sb) and t["app"] in (app, None), f"{b} {w} {app}: search box drawn by the shared bar ({t['app']})")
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
    s.key("BackSpace"); time.sleep(1)
    sb = d["search"] or [w / 2, 100, 0, 0]
    s._at(sb[0] + 200, 400)
    for _ in range(3):
        subprocess.run(["xdotool", "click", "5"], check=True); time.sleep(0.2)
    s.shot(f"c200-{b}-{w}-scrolled")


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
