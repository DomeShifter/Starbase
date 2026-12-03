#!/usr/bin/env python3
# Last updated: 2026-12-03T07:09:28Z
"""Card 191 real input: big libraries scroll smoothly (Chromium + Firefox, dark).

Run once per build (main, then the PR; same sizes) and compare the printed FRAMES lines:
    C191_PICS=18000 C191_FILES=5000 \\
    ~/.claude/tools/starbase-browser-kit run c191 testing/card191-big-libraries-input.py
Small dry run first: C191_PICS=300 C191_FILES=300.

The kit recreates the `claude` account per browser session, so each browser seeds its own copy:
unique tiny JPEGs (one canvas JPEG plus unique trailing bytes, so Photos does not dedup them) in
claude/c191-pics, and small text files in claude/c191-big. Then per browser:
 1. Photos library (dated view): frame times (requestAnimationFrame gaps, median and p95 ms) idle
    for 2 s and while wheel-scrolling 60 steps; the layout key does not change while idle.
 2. Flat grid (the picture folder in My Files view): idle frames add no `flat_builds`; a window
    resize adds at least one; frame times idle and scrolling.
 3. Drive, folder c191-big: `drive_rows_drawn` < 200 while it holds thousands; frame times idle
    and scrolling; click a row, Shift+click six rows on: a range is selected.
 4. Typing "f01" in Drive: frame times while typing.
Prints `FRAMES <where> <browser> scroll median=.. p95=.. idle median=.. p95=..`. Exit 1 on any FAIL.
"""
import base64, json, os, sys, time
from urllib.parse import quote
from starbase_browser import session

PICS = int(os.environ.get("C191_PICS", "18000"))
FILES = int(os.environ.get("C191_FILES", "5000"))
FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(page):
    page.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(page.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(page, target, **kw):
    return json.loads(page.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(target)},{json.dumps(kw)}))"))


def home(page):
    return state(page).get("home") or {}


def photos_state(page):
    return home(page).get("photos") or {}


def wait(fn, secs=60):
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


# Frame times from the page itself: gaps between animation frames (works on main and the PR alike).
FRAME_JS = """ms => new Promise(res => { const d = []; let last = performance.now(); const end = last + ms;
  const f = t => { d.push(t - last); last = t; if (t < end) requestAnimationFrame(f);
    else { d.sort((a, b) => a - b); res([d[Math.floor(d.length / 2)] || 0, d[Math.floor(d.length * 0.95)] || 0, d.length]); } };
  requestAnimationFrame(f); })"""


def frames(page, ms, during=None):
    """(median, p95, count) frame gap in ms over `ms`; `during` runs meanwhile (wheel, typing)."""
    h = page.evaluate_handle(f"window.__c191 = ({FRAME_JS})({int(ms)})")
    if during:
        during()
    h.dispose()
    return page.evaluate("async () => await window.__c191")


def report(where, b, scroll, idle):
    print(f"FRAMES {where} {b} scroll median={scroll[0]:.1f} p95={scroll[1]:.1f} n={scroll[2]} "
          f"idle median={idle[0]:.1f} p95={idle[1]:.1f} n={idle[2]}", flush=True)


def wheel(p, dy, n=60):
    return lambda: [(p.mouse.wheel(0, dy), time.sleep(0.05)) for _ in range(n)]


def seed(s):
    r = s.ctx.request
    for name in ("c191-pics", "c191-big"):
        mk = r.post(s.base + "/api/folders?path=claude&name=" + quote(name))
        assert mk.status in (200, 201, 409), f"make folder {name}: {mk.status}"
    base = base64.b64decode(s.page.evaluate("""() => { const c = document.createElement('canvas'); c.width = 64; c.height = 48;
      const x = c.getContext('2d'); x.fillStyle = '#4a7'; x.fillRect(0, 0, 64, 48); x.fillStyle = '#fff'; x.fillRect(8, 8, 20, 12);
      return c.toDataURL('image/jpeg', 0.8).split(',')[1]; }"""))
    t, ok = time.time(), 0
    jobs = [("claude/c191-pics", f"p{i:05d}.jpg", base + f"c191-{i}".encode()) for i in range(PICS)]
    jobs += [("claude/c191-big", f"f{i:05d}.txt", f"file {i}\n".encode()) for i in range(FILES)]
    for folder, name, data in jobs:  # the request context is not thread-safe: in order
        res = r.post(s.base + f"/api/files?folder={quote(folder)}&name={quote(name)}&as_is=1", data=data,
                     headers={"content-type": "application/octet-stream"})
        ok += res.status in (200, 201)
    check(ok == len(jobs), f"seeded {ok}/{len(jobs)} files in {time.time() - t:.0f} s")
    r.post(s.base + "/api/photos/enable?folder=" + quote("claude/c191-pics"))
    ready = lambda: sum(1 for p in r.get(s.base + "/api/photos?folder=claude%2Fc191-pics&sub=1").json().get("photos", [])
                        if p.get("state") == "ready") >= PICS
    check(bool(wait(ready, 3 * 3600)), f"Photos read all {PICS} pictures")


def photos(s, b):
    p = s.page
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=True)
    L = wait(lambda: (lambda l: l if l.get("dated") and l.get("grid") and l.get("total", 0) > 0 else None)(
        photos_state(p).get("library") or {}), 120)
    if not check(bool(L), f"{b}: library shows dated pictures"):
        return
    g = L["grid"]
    p.mouse.move((g[0] + g[2]) / 2, (g[1] + g[3]) / 2)
    idle = frames(p, 2000)
    check((photos_state(p).get("library") or {}).get("total") == L.get("total"), f"{b}: an idle library keeps its layout")
    scroll = frames(p, 4000, wheel(p, 400))
    report("photos-library", b, scroll, idle)
    s.shot(f"c191-{b}-library")
    # Flat grid: the picture folder in My Files view (no day headings).
    run(p, "home:folder", path="claude/c191-pics")
    time.sleep(2)
    builds = photos_state(p).get("flat_builds", 0)
    idle = frames(p, 2000)
    check(photos_state(p).get("flat_builds", 0) == builds, f"{b}: an idle flat grid is not rebuilt")
    scroll = frames(p, 4000, wheel(p, 400))
    report("photos-flat", b, scroll, idle)
    builds = photos_state(p).get("flat_builds", 0)
    p.set_viewport_size({"width": 1100, "height": 800})
    time.sleep(1.5)
    grew = photos_state(p).get("flat_builds", 0) - builds
    check(grew >= 1, f"{b}: a resize rebuilds the flat layout (+{grew})")
    p.set_viewport_size({"width": 1300, "height": 900})
    s.shot(f"c191-{b}-flat")


def drive(s, b):
    p = s.page
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=False)
    run(p, "home:folder", path="claude/c191-big")
    H = wait(lambda: (lambda h: h if h.get("drive_rows_drawn", 0) > 0 else None)(home(p)), 60)
    if not check(bool(H), f"{b}: Drive shows the big folder"):
        return
    check(H["drive_rows_drawn"] < 200, f"{b}: only rows on screen are drawn ({H['drive_rows_drawn']})")
    p.mouse.move(650, 500)
    idle = frames(p, 2000)
    scroll = frames(p, 4000, wheel(p, 600))
    report("drive-list", b, scroll, idle)
    for _ in range(40):
        p.mouse.wheel(0, -2000)
    time.sleep(0.5)
    p.mouse.click(400, 260)
    p.keyboard.down("Shift")
    p.mouse.click(400, 260 + 6 * 36)
    p.keyboard.up("Shift")
    time.sleep(0.5)
    sel = home(p).get("selected") or []
    check(len(sel) >= 2, f"{b}: Shift-click selects a range ({len(sel)})")
    typing = frames(p, 3000, lambda: p.keyboard.type("f01", delay=120))
    report("drive-search-typing", b, typing, idle)
    s.shot(f"c191-{b}-drive")


def main():
    for b in ("chromium", "firefox"):
        with session(browser=b) as s:
            seed(s)
            photos(s, b)
            drive(s, b)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS))
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
