#!/usr/bin/env python3
"""Card 181 PR D side check: the shared house::page_title_row became one button tall. Read-only: opens Albums,
People, Moments, Duplicates and All photos (Library) at 1280 and records the centre points of the page title, the
top search box and the sidebar menu item, so a run on a base server/production (before) and on the PR (after) can
be compared (left edges are measured on the shots). Asserts: title and search box found (All photos has its own
header, no page_title_row); typing in the search box sets home.photos.searching.
Run:  card181-d-title-rows-input.py TESTN [browsers]      (before: STARBASE_PROD=1 CPW=... with any TESTN)
Missing title/search rects FAIL. Shots: c181d-rows-<browser>-<view>. Prints one JSON line per view."""
import json, os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []
VIEWS = ("albums", "people", "moments", "duplicates", "all")


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def snap(s, key):
    try:
        return s.snapshot(key) or {}
    except Exception:
        return {}


def run(s, b):
    tg = lambda: snap(s, "targets")
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    for v in VIEWS:
        s.click_text(f"photos:menu:view:{v}"); time.sleep(2.5)
        t = tg(); title, search = t.get("photos:page-title"), t.get("photo-search")
        print("ROW", json.dumps({"browser": b, "view": v, "title": title, "search": search,
                                 "menu": t.get(f"photos:menu:view:{v}")}), flush=True)
        s.shot(f"c181d-rows-{b}-{v}")
        # Targets are centre points. All photos has no page_title_row (its own header), so only the search box there.
        check(bool(search) and (v == "all" or bool(title)), f"{b} {v}: title and search box found")
    # Smoke (once per browser): type into the search box (wheel scroll is asserted in card181-d-places-switch).
    s.click_text("photos:menu:view:all"); time.sleep(2)
    s.click_text("photo-search"); s.key("a"); time.sleep(1.5)
    check(bool(snap(s, "home.photos").get("searching")), f"{b}: typing in the search box searches")
    s.key("BackSpace"); time.sleep(1.5)
    check(not snap(s, "home.photos").get("searching"), f"{b}: clearing the search ends it")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            run(s, b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181dr",
                                shots_to=os.path.expanduser("~/.cache/starbase-shots/" + os.environ.get("SHOTS", "a181d"))))
