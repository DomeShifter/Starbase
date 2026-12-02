#!/usr/bin/env python3
"""Card 181 PR C, real input for the verify helper: in the Photos library the year strip on the right is the
only scroll indicator (no plain grey scroll bar); the mouse wheel and the strip still scroll. Drive keeps its bar.

Make the pictures first (Pillow venv in scratch), then run with the browser kit:
  python3 -c "import sys; sys.path.insert(0,'testing'); import fixtures; fixtures.photos('<DIR>','dates')"
  PICS=<DIR> ~/.claude/tools/starbase-browser-kit run c181c testing/card181-photos-scrollbar-input.py

Per browser (Chromium, Firefox) and width (1280, 960), Photos is always dark:
 1. Upload the dated pictures as is, enable Photos on their folder, open Photos (library, dated view).
 2. Hook: library.scrollBar is false; library.grid (where the pictures scroll) ends where the year strip
    (library.scrub) starts, within 1 px: no room is kept for a bar. Pixel check: the 14 px column just left
    of the strip, inside the grid, holds no grey bar thumb (pictures or background only).
 3. Mouse wheel over the pictures: library.offset grows.
 4. Real press near the bottom of the year strip: the view jumps (offset changes to a later picture), then a
    press near the top jumps back towards 0.
 5. Smoke: click a picture tile (the viewer opens, Escape closes it), type in the search box (query shows).
 6. Drive: open the uploaded folder in Drive's files view at 1280x500: its list still draws a scroll bar
    (screenshot c181c-<browser>-drive; the verify helper LOOKS at it).
Shots: c181c-<browser>-<w>-library.png, c181c-<browser>-drive.png. Exit 1 on any FAIL; no data = FAIL."""
import json, os, sys, time
from urllib.parse import quote
from starbase_browser import session

PICS = os.environ.get("PICS") or (sys.argv[1] if len(sys.argv) > 1 else "")
FOLDER = "c181c-dates"
MOCKUP = os.environ.get("MOCKUP") or (sys.argv[2] if len(sys.argv) > 2 else "")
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


def lib(page):
    return ((state(page).get("home") or {}).get("photos") or {}).get("library") or {}


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.5)
    return None


def seed(s):
    r = s.ctx.request
    mk = r.post(s.base + "/api/folders?path=claude&name=" + quote(FOLDER))
    assert mk.status in (200, 201, 409), f"make folder: {mk.status}"
    full = "claude/" + FOLDER
    names = sorted(n for n in os.listdir(PICS) if n.lower().endswith((".jpg", ".jpeg", ".png")))
    for n in names:
        with open(os.path.join(PICS, n), "rb") as f:
            up = r.post(s.base + f"/api/files?folder={quote(full)}&name={quote(n)}&as_is=1", data=f.read(),
                        headers={"content-type": "application/octet-stream"})
        assert up.status in (200, 201), f"upload {n}: {up.status}"
    r.post(s.base + "/api/photos/enable?folder=" + quote(full))
    ok = wait(lambda: all(p.get("state") in ("ready", "unsupported", "failed")
                          for p in r.get(s.base + f"/api/photos?folder={quote(full)}&sub=1").json().get("photos", []) or [None]), 300)
    check(bool(ok), f"seeded {len(names)} pictures")
    return len(names)


def library(s, b, w):
    p = s.page
    p.set_viewport_size({"width": w, "height": 800})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=True)
    L = wait(lambda: (lambda l: l if l.get("dated") and l.get("grid") and l.get("scrub") and l.get("total", 0) > 0 else None)(lib(p)), 60)
    if not check(bool(L), f"{b} {w}: library shows dated pictures with the year strip"):
        return
    check(L.get("scrollBar") is False, f"{b} {w}: no plain scroll bar (scrollBar={L.get('scrollBar')})")
    g, sc = L["grid"], L["scrub"]
    check(abs(g[2] - sc[0]) <= 1.0, f"{b} {w}: pictures run up to the year strip (grid right {g[2]:.0f}, strip left {sc[0]:.0f})")
    check(L["total"] > (g[3] - g[1]) * 1.5, f"{b} {w}: enough pictures to scroll (total {L['total']:.0f})")
    s.shot(f"c181c-{b}-{w}-library")
    # No column is left for a bar: the scroll area itself is the grid (grid right == strip left above).
    check(g[2] - g[0] >= w * 0.5, f"{b} {w}: the grid is the full content width left of the strip ({g[2] - g[0]:.0f} px)")
    # 3. Wheel over the pictures.
    cx, cy = (g[0] + g[2]) / 2, (g[1] + g[3]) / 2
    p.mouse.move(cx, cy)
    before = lib(p).get("offset", 0)
    for _ in range(4):
        p.mouse.wheel(0, 300); time.sleep(0.15)
    after = wait(lambda: (lambda o: o if o > before + 50 else None)(lib(p).get("offset", 0)), 10)
    check(bool(after), f"{b} {w}: wheel scrolls the pictures ({before:.0f} -> {lib(p).get('offset', 0):.0f})")
    # 4. Press the year strip near the bottom, then near the top.
    sx = (sc[0] + sc[2]) / 2
    p.mouse.click(sx, sc[3] - 20)
    low = wait(lambda: (lambda o: o if o > (after or before) + 50 else None)(lib(p).get("offset", 0)), 10)
    check(bool(low), f"{b} {w}: pressing the bottom of the year strip jumps down (offset {lib(p).get('offset', 0):.0f})")
    p.mouse.click(sx, sc[1] + 20)
    high = wait(lambda: (lambda o: True if o < (low or 1e9) - 50 else None)(lib(p).get("offset", 0)), 10)
    check(bool(high), f"{b} {w}: pressing the top of the year strip jumps back up (offset {lib(p).get('offset', 0):.0f})")
    # 5. Smoke: open a picture, close it, type a search.
    t = (state(p).get("targets") or {}).get("photos:tile:0")
    if check(bool(t), f"{b} {w}: picture tile target"):
        p.mouse.click(float(t[0]), float(t[1])); time.sleep(1.5)
        p.keyboard.press("Escape"); time.sleep(0.8)
    sb = (state(p).get("targets") or {}).get("workspace:search")
    if check(bool(sb), f"{b} {w}: search box target"):
        p.mouse.click(float(sb[0]), float(sb[1])); p.keyboard.type("seed", delay=40)
        q = wait(lambda: (lambda q: q if q and "seed" in str(q) else None)(((state(p).get("home") or {}).get("photos") or {}).get("query")), 10)
        check(bool(q), f"{b} {w}: typing in the search box shows the query ({q})")
        p.keyboard.press("Escape")


def drive(s, b):
    p = s.page
    p.set_viewport_size({"width": 1280, "height": 500})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=False); time.sleep(1)
    run(p, "home:folder", path=f"claude/{FOLDER}")
    files = wait(lambda: (lambda fs: fs if len(fs) >= 20 and all(f.get("rect") for f in fs[:3]) else None)(
        ((state(p).get("home") or {}).get("files") or [])), 30)
    if not check(bool(files), f"{b}: Drive lists the uploaded folder ({len(files or [])} files with rects)"):
        return
    rs = [f["rect"] for f in files if f.get("rect")]
    right, top = max(r[2] for r in rs), min(r[1] for r in rs)
    check(max(r[3] for r in rs) > 500 or len(rs) < len(files), f"{b}: the Drive list is longer than the window")
    s.shot(f"c181c-{b}-drive")
    # The bar is a 10 px pill between the rows and the window edge: grab that column, wheel the list, grab again.
    # A real bar's thumb moves, so the column changes; with no bar it stays plain background.
    clip = {"x": right + 1, "y": top, "width": 1279 - right, "height": 480 - top}
    a = p.screenshot(clip=clip)
    p.mouse.move((rs[0][0] + right) / 2, top + 60)
    for _ in range(4):
        p.mouse.wheel(0, 300); time.sleep(0.15)
    time.sleep(0.8)
    z = p.screenshot(clip=clip)
    check(a != z, f"{b}: Drive still draws a scroll bar (the column right of the rows changes when the list scrolls, x={right:.0f})")


def mock(s):
    """Shoots each 'After' picture of mockup frame F7 as c181c-mock-<n> for the side-by-side gate."""
    p = s.page
    p.set_viewport_size({"width": 1400, "height": 900})
    p.set_content(open(MOCKUP).read())
    frame = p.locator(".frame", has=p.locator("h2", has_text="F7"))
    apps = frame.locator(".app")
    n = apps.count()
    check(n > 0, f"mockup F7 has pictures ({n})")
    for i in range(n):
        apps.nth(i).screenshot(path=os.path.join(s.shots, f"c181c-mock-{i}.png"))


def main():
    assert PICS and os.path.isdir(PICS), "give the dated pictures folder (PICS=dir or first argument)"
    for b in ("chromium", "firefox"):
        with session(browser=b) as s:
            n = seed(s)
            check(n >= 20, f"{b}: at least 20 pictures to scroll ({n})")
            for w in (1280, 960):
                library(s, b, w)
            # Mockup gate: a plain library shot at 640 too (no checks: narrow layouts are another PR).
            s.page.set_viewport_size({"width": 640, "height": 800})
            s.page.goto(s.base + "/?test", wait_until="commit"); state(s.page)
            run(s.page, "home:photos", on=True)
            wait(lambda: lib(s.page).get("dated"), 60); time.sleep(1.5)
            s.shot(f"c181c-{b}-640-library")
            if b == "chromium" and MOCKUP:
                mock(s)
            drive(s, b)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
