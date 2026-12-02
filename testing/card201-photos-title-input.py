#!/usr/bin/env python3
"""Card 201 real input, for the verify helper: every Photos page title is the same shared page title, so
All photos (the library), People, Places and Duplicates put it at the same place in the same size.
Before: All photos' title was 20 px and sat about 7 px higher than the others (22 px, centred on a button-tall row).

Needs some pictures in Photos (any; e.g. testing/seed.py, uploads as_is=1). Run with the browser kit:
  ~/.claude/tools/starbase-browser-kit run c201 testing/card201-photos-title-input.py

Per browser (Chromium, Firefox) and width (1280, 960), Photos is always dark:
 1. Seed 40 pictures (canvas JPEGs) in c201-pics, shown as photos. Open Photos (?test), then for All photos,
    People, Places, Duplicates: a REAL click on the side-menu row (target photos:menu:view:<key>).
 2. Hook: photos:page-title exists; its left edge, top and height (text size) are recorded; pageTitle in the
    Photos snapshot names the page ("All photos", "People", "Places", "Duplicates").
 3. Shot c201-<browser>-<w>-<page>; on All photos the card 109 smoke: click a picture, type in the search box,
    wheel-scroll the grid, each must change the screen. Then a folder in Photos and in Drive keeps its smaller title.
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


FOLDER = "c201-pics"


def seed(s):
    """40 distinct small JPEGs (canvas-made, so no Pillow on the browser box) in FOLDER, shown as photos.
    Counts must be > 0: an empty library = FAIL, never a silent pass."""
    p, r = s.page, s.ctx.request
    global FOLDER
    FOLDER = "c201-pics"
    made = r.post(s.base + f"/api/folders?name={FOLDER}")
    try:
        FOLDER = (made.json() or {}).get("path") or FOLDER
    except Exception:
        pass
    print("seed folder", FOLDER, made.status, flush=True)
    have = {x["name"] for x in (r.get(s.base + f"/api/photos?folder={FOLDER}&sub=1").json() or {}).get("photos", [])} if r.get(s.base + f"/api/photos?folder={FOLDER}&sub=1").ok else set()
    for i in range(40):
        n = f"c201-{i:02d}.jpg"
        if n in have:
            continue
        b64 = p.evaluate("""i => { const c = document.createElement('canvas'); c.width = 160; c.height = 120;
            const g = c.getContext('2d'); g.fillStyle = `hsl(${i * 9},70%,${30 + (i % 5) * 10}%)`; g.fillRect(0, 0, 160, 120);
            g.fillStyle = '#fff'; g.font = '40px sans-serif'; g.fillText(String(i), 40, 75);
            return c.toDataURL('image/jpeg', 0.9).split(',')[1]; }""", i)
        import base64
        up = r.post(s.base + f"/api/files?folder={FOLDER}&name={n}&as_is=1", data=base64.b64decode(b64), headers={"content-type": "application/octet-stream"})
        check(up.ok, f"upload {n} ({up.status})")
    check(r.post(s.base + f"/api/photos/enable?folder={FOLDER}").ok, "enable Photos on the seed folder")
    ready = wait(lambda: (lambda rows: len(rows) >= 40 and all(x["state"] != "pending" for x in rows))(
        r.get(s.base + f"/api/photos?folder={FOLDER}&sub=1").json().get("photos", [])), 120)
    check(bool(ready), "40 seed pictures indexed")


def click_row(page, key):
    """A REAL click on the side-menu row (photos:menu:view:<key>; the side column is there at 1280 and 960)."""
    xy = wait(lambda: (state(page).get("targets") or {}).get(f"photos:menu:view:{key}"), 10)
    if not xy:
        return False
    page.mouse.click(xy[0], xy[1])
    return True


def changed(p, act, what):
    clip = {"x": 300, "y": 150, "width": 600, "height": 500}
    a = p.screenshot(clip=clip)
    act()
    time.sleep(1.5)
    return check(a != p.screenshot(clip=clip), what)


def smoke(s, b, w):
    """Card 109 smoke on All photos: click into the grid (viewer opens), type into the search box, wheel-scroll."""
    p = s.page
    t = wait(lambda: (state(p).get("targets") or {}).get("photos:tile:0"), 20)
    if not check(bool(t), f"{b} {w} smoke: photos:tile:0 shown"):
        return
    changed(p, lambda: p.mouse.click(t[0], t[1]), f"{b} {w} smoke: click on a picture took effect")
    p.keyboard.press("Escape")
    time.sleep(1.5)
    changed(p, lambda: (p.mouse.move(w * 0.6, 500), p.mouse.wheel(0, 600)), f"{b} {w} smoke: wheel-scroll moved the grid")
    q = (state(p).get("targets") or {}).get("photo-search")
    if check(bool(q), f"{b} {w} smoke: search box target"):
        p.mouse.click(q[0], q[1])
        time.sleep(0.5)
        changed(p, lambda: p.keyboard.type("smk", delay=60), f"{b} {w} smoke: typing in the search box took effect")
        for _ in range(3):
            p.keyboard.press("Backspace")
        p.keyboard.press("Escape")
        time.sleep(1)


def open_photos_folder(p):
    """REAL clicks in the Photos folder tree: open My files' arrow (photos:tree:toggle:<id>) until the seed folder's
    row (photos:tree:row:<id containing c201-pics>) shows, then click it."""
    for _ in range(4):
        tg = state(p).get("targets") or {}
        row = next((v for k, v in tg.items() if k.startswith("photos:tree:row:") and "c201-pics" in k), None)
        if row:
            p.mouse.click(row[0], row[1])
            return True
        tog = next((v for k, v in tg.items() if k.startswith("photos:tree:toggle:")), None)
        if not tog:
            return False
        p.mouse.click(tog[0], tog[1])
        time.sleep(1.5)
    return False


def folder_title(s, b, w, app, ref_h):
    """Opening a folder keeps the folder's own (smaller) title, not the page title."""
    p = s.page
    if app == "photos":
        run(p, "home:photos", on=True)
        check(open_photos_folder(p), f"{b} {w}: real click on the c201-pics row in the Photos folder tree")
    else:
        run(p, "home:photos", on=False)
        run(p, "home:folder", path=FOLDER)
    k = f"{app}:head:title"
    sz = wait(lambda: (state(p).get("target_sizes") or {}).get(k), 20)
    if not check(bool(sz), f"{b} {w}: {app} folder {FOLDER} shows {k}"):
        return
    time.sleep(1.5)
    st = state(p)
    sz = (st.get("target_sizes") or {}).get(k) or sz
    check(sz[1] < ref_h - 0.5, f"{b} {w}: {app} folder title height {sz[1]:.1f} stays smaller than the page title {ref_h:.1f}")
    if app == "photos":
        check(((st.get("home") or {}).get("photos") or {}).get("pageTitle") is None, f"{b} {w}: Photos folder is not a page title")
    s.shot(f"c201-{b}-{w}-{app}-folder")


def one(s, b, w):
    p = s.page
    p.set_viewport_size({"width": w, "height": 800})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=True)
    got = {}
    for key, word in PAGES:
        if not check(click_row(p, key), f"{b} {w}: real click on the {word} side-menu row"):
            continue
        box = wait(lambda: (lambda x: x if x and x["pageTitle"] == word else None)(title_box(p)), 20)
        if not check(bool(box), f"{b} {w}: {word} shows the shared page title (got {title_box(p)})"):
            continue
        time.sleep(1.5)
        box = title_box(p) or box
        got[word] = box
        s.shot(f"c201-{b}-{w}-{key}")
        print(f"  {b} {w} {word}: left {box['left']:.1f} top {box['top']:.1f} height {box['height']:.1f}", flush=True)
        if key == "all":
            smoke(s, b, w)
    if not check(len(got) == len(PAGES), f"{b} {w}: all four titles measured ({len(got)})"):
        return
    ref = got["People"]
    for word, box in got.items():
        for k in ("left", "top", "height"):
            check(abs(box[k] - ref[k]) <= 1.0, f"{b} {w}: {word} title {k} {box[k]:.1f} == People {ref[k]:.1f}")
    for app in ("photos", "drive"):
        folder_title(s, b, w, app, ref["height"])


def main():
    for b in ("chromium", "firefox"):
        with session(browser=b) as s:
            s.page.goto(s.base + "/?test", wait_until="commit")
            state(s.page)
            seed(s)
            for w in (1280, 960):
                one(s, b, w)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
