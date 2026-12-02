#!/usr/bin/env python3
"""Card 201 real input, for the verify helper: every Photos page title is the same shared page title, so
All photos (the library), People, Places and Duplicates put it at the same place in the same size.
Before: All photos' title was 20 px and sat about 7 px higher than the others (22 px, centred on a button-tall row).

Needs some pictures in Photos (any; e.g. testing/seed.py, uploads as_is=1). Run with the browser kit:
  ~/.claude/tools/starbase-browser-kit run c201 testing/card201-photos-title-input.py

Per browser (Chromium, Firefox) and width (1280, 960), Photos is always dark:
 1. Open Photos (?test), enable it, then for All photos, People, Places, Duplicates: a REAL click on the side
    menu row (target photos:menu:<key>; the drawer at 960 is opened first if the row is not on screen).
 2. Hook: photos:page-title exists; its left edge, top and height (text size) are recorded; pageTitle in the
    Photos snapshot names the page ("All photos", "People", "Places", "Duplicates").
 3. Smoke: wheel-scroll over the main content (no error), shot c201-<browser>-<w>-<page>.png.
 4. All four pages: left edge, top and height equal within 1 px. The verify helper LOOKS at the four shots
    of one width side by side (titles line up, same size).
Exit 1 on any FAIL; a page with no title measured = FAIL."""
import json, sys, time
from starbase_browser import session

PAGES = [("all", "All photos"), ("people", "People"), ("places", "Places"), ("duplicates", "Duplicates")]
FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(page):
    page.wait_for_function("window.starsheets", timeout=180_000)
    got = json.loads(page.evaluate("async () => await starsheets.wait(starsheets.state())"))
    return got.get("ok") or {}


def run(page, target, **kw):
    return json.loads(page.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(target)},{json.dumps(kw)}))"))


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.4)
    return None


def title_box(page):
    st = state(page)
    c, s = (st.get("targets") or {}).get("photos:page-title"), (st.get("target_sizes") or {}).get("photos:page-title")
    if not (c and s):
        return None
    shown = ((st.get("home") or {}).get("photos") or {}).get("pageTitle")
    return {"left": c[0] - s[0] / 2, "top": c[1] - s[1] / 2, "height": s[1], "pageTitle": shown}


def click_row(page, key):
    t = lambda: (state(page).get("targets") or {}).get(f"photos:menu:{key}")
    xy = t()
    if not xy:
        # 960: the side menu is in the drawer behind "Menu".
        m = (state(page).get("targets") or {}).get("photos:drawer") or (state(page).get("targets") or {}).get("photos:menu")
        if m:
            page.mouse.click(m[0], m[1])
            xy = wait(t, 5)
    if not xy:
        return False
    page.mouse.click(xy[0], xy[1])
    return True


def one(s, b, w):
    p = s.page
    p.set_viewport_size({"width": w, "height": 800})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=True)
    run(p, "home:photos:enable")
    got = {}
    for key, word in PAGES:
        if not check(click_row(p, key), f"{b} {w}: real click on the {word} side-menu row"):
            run(p, "home:photos:tab", tab="photos" if key == "all" else key)
        box = wait(lambda: (lambda x: x if x and x["pageTitle"] == word else None)(title_box(p)), 20)
        if not check(bool(box), f"{b} {w}: {word} shows the shared page title (got {title_box(p)})"):
            continue
        time.sleep(0.8)
        p.mouse.move(w * 0.6, 500)
        p.mouse.wheel(0, 300)
        time.sleep(0.5)
        box = title_box(p) or box
        got[word] = box
        s.shot(f"c201-{b}-{w}-{key}")
        print(f"  {b} {w} {word}: left {box['left']:.1f} top {box['top']:.1f} height {box['height']:.1f}", flush=True)
    if not check(len(got) == len(PAGES), f"{b} {w}: all four titles measured ({len(got)})"):
        return
    ref = got["People"]
    for word, box in got.items():
        for k in ("left", "top", "height"):
            check(abs(box[k] - ref[k]) <= 1.0, f"{b} {w}: {word} title {k} {box[k]:.1f} == People {ref[k]:.1f}")


def main():
    for b in ("chromium", "firefox"):
        with session(browser=b) as s:
            for w in (1280, 960):
                one(s, b, w)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
