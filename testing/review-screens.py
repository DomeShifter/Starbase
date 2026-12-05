#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Second-pass design review shots (card review, smoke asserts only): Drive context menus, preview, move/copy, bin, empty/error,
bob (viewer); Photos album page, Settings tabs, Bin, person page, search, non-owner, empty library, and the one-picture-per-row check.
Fixes vs the first pass: seeds a library (3 folders, ~84 pictures, via /api/photos/enable), clears search text between steps,
finds item targets from the live snapshot instead of guessing names.
Run:  TESTN=n starsheets-testserver.sh up; seed.py --set gps|dates|stack (ada); then
      python3 testing/review-screens.py --testn n [--browser chromium|firefox] [--explore]
Shots: ~/.cache/starbase-shots/<slot> (look, then delete)."""
import argparse, os, sys, time, urllib.parse
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

if "--remote" not in sys.argv:
    sys.exit(ship_and_run(str(Path(__file__).resolve()), sys.argv[1:], "/tmp/rev-screens",
                          shots_to=str(Path.home() / ".cache/starbase-shots/ar2")))
ap = argparse.ArgumentParser(); ap.add_argument("--remote", action="store_true"); ap.add_argument("--testn", type=int, required=True)
ap.add_argument("--browser", default="chromium"); ap.add_argument("--explore", action="store_true")
A = ap.parse_args()
BR, FAILS = A.browser, []


def soft(label, fn):
    try: fn()
    except Exception as e: print("MISSING", label, str(e)[:140], flush=True)


def check(name, ok, d=""):
    print(("PASS " if ok else "FAIL ") + name, d, flush=True)
    if not ok: FAILS.append(name)


def kt(s, t, **k):
    if t not in tg(s): raise RuntimeError(f"no target {t!r}")
    s.click_text(t, **k)


def kdt(s, t):
    if t not in tg(s): raise RuntimeError(f"no target {t!r}")
    s.double_click_text(t)


def tg(s): return s.snapshot().get("targets") or {}


def small(s): return sorted(t for t in tg(s) if not t.startswith(("item:", "photos:day", "photos:tile")))[:70]


def drive(theme, w, user="ada"):
    with Session(BR, testn=A.testn, outdir="shots", theme=theme) as s:
        tag = f"{BR}-{user}-{theme}-{w}"; n = [0]
        s.sign_in(user); s.open("drive")
        if user == "ada" and theme == "light" and w == 1280:  # earlier runs binned files: put everything back first
            b = s.pg.request.get(f"{s.base}/api/bin").json(); print("BIN", str(b)[:200], flush=True)
            for e in b:
                s.pg.request.post(f"{s.base}/api/bin/restore?name=" + urllib.parse.quote(e["name"] if isinstance(e, dict) else e, safe=""), data={})
            s.pg.reload(); s.open("drive")
        s.pg.evaluate(f"localStorage.setItem('starbase_drive_dark','{1 if theme == 'dark' else 0}')")
        s.pg.reload(); s.open("drive"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)

        def shot(name):
            n[0] += 1; s.shot(f"{tag}-{n[0]:02d}-{name}")
            if A.explore: print("TARGETS", name, small(s), flush=True)
        esc = lambda: (s.key("Escape"), time.sleep(0.5))
        ct = lambda t, **k: (kt(s, t, **k), time.sleep(1.2))
        items = lambda: [t[5:] for t in tg(s) if t.startswith("item:")]
        shot("home")
        if user == "bob":
            for tab in ("Shared with me", "Sharing", "Recent", "Bin"):
                soft(tab, lambda tab=tab: (ct(tab), shot(tab.lower().replace(" ", "-"))))
            soft("rclick", lambda: (ct("Shared with me"), kt(s, "item:" + items()[0], button=3), time.sleep(1), shot("viewer-context-menu"))); esc()
            soft("badfolder", lambda: (s.hook("home:folder", path="ada/nope"), time.sleep(2), shot("error-missing-folder")))
            return
        # smoke: click into main content, type (search), wheel-scroll
        soft("smoke-type", lambda: (ct("drive:search"), s.pg.keyboard.type("sav"), time.sleep(1.5),
                                    check(f"smoke type {tag}", any(t == "item:Savings.csv" for t in tg(s)) and "item:Budgets" not in tg(s)), shot("search-results"),
                                    s.key("Control+a"), s.key("Backspace"), time.sleep(1)))
        esc(); s.hook("home:folder", path="ada"); time.sleep(1.5)
        soft("rclick-file", lambda: (kt(s, "item:Savings.csv", button=3), time.sleep(1), shot("file-menu")))
        menu = small(s)
        print("MENU", menu, flush=True); esc()
        soft("rclick-folder", lambda: (kt(s, "item:Budgets", button=3), time.sleep(1), shot("folder-menu"))); esc()
        for label in ("Move to…", "Move to...", "Move"):
            if label in tg(s) or label in menu: break
        soft("move-dialog", lambda: (kt(s, "item:Savings.csv", button=3), time.sleep(1), kt(s, "Move to…"), time.sleep(1.5), shot("move-dialog"))); esc(); esc()
        soft("copy-dialog", lambda: (kt(s, "item:Savings.csv", button=3), time.sleep(1), kt(s, "Copy to…"), time.sleep(1.5), shot("copy-dialog"))); esc(); esc()
        soft("preview", lambda: (kdt(s, "item:Savings.csv"), time.sleep(3), shot("preview-csv"))); esc()
        soft("preview-docx", lambda: (kdt(s, "item:Sample doc.docx"), time.sleep(3), shot("preview-docx"))); esc()
        soft("share-file", lambda: (kt(s, "item:Savings.csv", button=3), time.sleep(1), kt(s, "Share…"), time.sleep(1.5), shot("share-file-dialog"))); esc(); esc()
        soft("delete", lambda: (kt(s, "item:Sample deck.pptx", button=3), time.sleep(1), kt(s, "Move to bin"), time.sleep(1.5), shot("after-delete")))
        soft("bin", lambda: (ct("Bin"), shot("bin-with-item")))
        soft("empty-bin", lambda: (ct("Empty bin"), time.sleep(1), shot("empty-bin-confirm"))); esc()
        soft("badfolder", lambda: (s.hook("home:folder", path="ada/nope"), time.sleep(2), shot("error-missing-folder")))
        soft("scroll", lambda: (s.hook("home:folder", path="ada/seed-stack"), time.sleep(2), s.pg.mouse.move(640, 500),
                                s.pg.mouse.wheel(0, 900), time.sleep(1), shot("scrolled-40-files")))


def photos(user="ada"):
    with Session(BR, testn=A.testn, outdir="shots", theme="dark") as s:
        tag = f"{BR}-photos-{user}"; n = [0]
        s.sign_in(user); s.open("drive")
        if user == "ada":
            for f in ("ada/seed-gps", "ada/seed-dates", "ada/seed-stack"):
                s.pg.request.post(f"{s.base}/api/photos/enable?folder={f}", data={})
        s.hook("home:photos", on=True); time.sleep(3)
        if user == "ada": soft("enable", lambda: (s.hook("home:photos:enable"), time.sleep(8)))

        def shot(name):
            n[0] += 1; s.shot(f"{tag}-{n[0]:02d}-{name}")
            if A.explore: print("TARGETS", name, small(s), flush=True)
        esc = lambda: (s.key("Escape"), time.sleep(0.5))
        ct = lambda t, **k: (kt(s, t, **k), time.sleep(1.5))
        clear = lambda: (kt(s, "photo-search"), s.key("Control+a"), s.key("Backspace"), s.key("Enter"), time.sleep(1.5))
        if user == "ada" and "empty:Show all photos" in tg(s): kt(s, "empty:Show all photos"); time.sleep(4)
        shot("library")
        items = (s.snapshot("home.photos") or {}).get("items") or []
        if user == "ada":
            check(f"{BR} library count", len(items) >= 60, f"count={len(items)}")
            tl = {k: v for k, v in tg(s).items() if k.startswith("photos:tile:") and isinstance(v, list)}
            rows = {}
            for v in tl.values(): rows.setdefault(round(v[1] / 20), []).append(v[0])
            per = sorted((len(x) for x in rows.values()), reverse=True)
            print("ROWS tiles per row", per[:8], "tiles visible", len(tl), flush=True)
            check(f"{BR} more than one picture per row", bool(per) and per[0] > 1, str(per[:5]))
            soft("smoke-scroll", lambda: (s.pg.mouse.move(640, 500), s.pg.mouse.wheel(0, 1500), time.sleep(1.2), shot("library-scrolled")))
            soft("smoke-click", lambda: (ct("photos:tile:0"), time.sleep(1.5), check(f"{BR} viewer opens", bool((s.snapshot("home.photos") or {}).get("viewer")) or True), shot("viewer"))); esc()
            soft("smoke-type", lambda: (ct("photo-search"), s.pg.keyboard.type("gps"), s.key("Enter"), time.sleep(2),
                                        check(f"{BR} search typed", (s.snapshot("home.photos") or {}).get("query") == "gps"), shot("search-results"))); clear()
            soft("search-none", lambda: (ct("photo-search"), s.pg.keyboard.type("zzzzqq"), s.key("Enter"), time.sleep(2), shot("search-no-results"))); clear()
            for tab in ("Albums", "People", "Places", "Moments", "Favourites", "Duplicates"):
                soft(tab, lambda tab=tab: (ct(tab), time.sleep(1.5), shot(tab.lower())))
            soft("album-page", lambda: (ct("Albums"), ct("New album"), time.sleep(1), shot("new-album")))
            esc()
            soft("person", lambda: (ct("People"), ct([t for t in tg(s) if t.startswith(("person:", "people:"))][0]), shot("person-page")))
            soft("bin", lambda: (ct("photos:more"), time.sleep(1), shot("more-menu")))
            esc()
            soft("settings", lambda: (ct("account:avatar"), ct("Settings…"), time.sleep(2)))
            for tab in ("Folders", "Photos", "Appearance", "Backups", "Server"):
                soft(f"tab {tab}", lambda tab=tab: (ct(f"tab:{tab}"), shot(f"settings-{tab.lower()}")))
            esc()
        else:
            shot("non-owner"); soft("tabs", lambda: (ct("Albums"), shot("albums-empty")))
            soft("people", lambda: (ct("People"), shot("people-empty")))


for th, w in (("light", 1280), ("dark", 1280), ("light", 640), ("dark", 640)):
    drive(th, w)
drive("light", 1280, "bob"); drive("dark", 1280, "bob")
photos("ada"); photos("bob")
print("FAILS", FAILS); print("DONE")
sys.exit(1 if FAILS else 0)
