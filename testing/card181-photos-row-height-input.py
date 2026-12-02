#!/usr/bin/env python3
"""Real-input check of card 181 PR E (spec row 9, mockup F7): bigger picture rows in Photos, Chromium + Firefox.
Run:  python3 testing/card181-photos-row-height-input.py <TESTN> [chromium|firefox]
(ships itself to CT105 with starbase_ui.ship_and_run.) Test data: ada's library with mixed-shape pictures,
  seed.py --set oneday (30 pictures, one day, mixed shapes); fewer than 2 full rows on screen FAILS (no silent pass).
Per browser:
 1. 1280x800: open Photos (All photos). The snapshot's home.photos.tileHeights (each drawn tile's height,
    by index) for the full rows: the median is about 180 px (165..200). Production showed about 140-152.
 2. 960x800: the same rule, narrower: median about 180 px (165..200), 2 to 3 pictures per row (production ~110).
 3. Smoke at 1280: wheel-scroll the grid (the first tile's position changes), click tile 0 (the viewer opens),
    Escape closes it.
Shots: c181e-<browser>-<w>.png. Exit 1 on any FAIL."""
import os, sys, time, statistics
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def tg(s):
    try:
        return s.snapshot("targets") or {}
    except Exception:
        return {}


def heights(s):
    hs = s.snapshot("home.photos.tileHeights") or []
    return [float(h) for _, h in hs]


def visible_rows(s):
    """Rows drawn now: [(centre y, [(index, w, h), ...])] from the tile targets (centres) and target_sizes."""
    t, sz = tg(s), s.snapshot("target_sizes") or {}
    ys = {}
    for k, v in t.items():
        if k.startswith("photos:tile:") and k in sz:
            ys.setdefault(round(float(v[1])), []).append((int(k.rsplit(":", 1)[1]), float(sz[k][0]), float(sz[k][1])))
    return sorted(ys.items())


def measure(s, b, w, lo, hi, across=None):
    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(3)
    s.wait_for(lambda: len(heights(s)) >= 1, secs=40)
    # Back to the top, then wheel down until two full rows (2+ pictures, i.e. justified) are on screen.
    s.pg.mouse.move(w * 0.6, 450); s.pg.mouse.wheel(0, -20000); time.sleep(1.5)
    full = []
    for _ in range(25):
        rows = visible_rows(s)
        full = [r for _, r in rows if len(r) >= 2][:-1]  # a day's last row may be short: skip the last multi row
        if len(full) >= 2:
            break
        s.pg.mouse.wheel(0, 300); time.sleep(0.8)
    if not check(len(full) >= 2, f"{b} {w}: at least 2 full rows on screen ({[len(r) for _, r in visible_rows(s)]})"):
        s.shot(f"c181e-{b}-{w}")
        return
    hs = [h for r in full for _, _, h in r]
    med = statistics.median(hs)
    check(lo <= med <= hi, f"{b} {w}: median full-row height {med:.1f} px in {lo}..{hi} (rows {[[round(h) for _, _, h in r] for r in full]})")
    # The hook's own record of drawn heights agrees with the target sizes (indices it lists).
    th = dict((int(i), float(h)) for i, h in (s.snapshot("home.photos.tileHeights") or []))
    same = [abs(th[i] - h) < 1.0 for r in full for i, _, h in r if i in th]
    if same:  # the hook lists only the first 16 indices: an info line, not a check, when none are on screen
        check(all(same), f"{b} {w}: tileHeights agrees with target sizes ({len(same)} compared)")
    if across:
        avg = sum(len(r) for r in full) / len(full)
        check(across[0] <= avg <= across[1], f"{b} {w}: {avg:.2f} pictures per full row in {across} (rows {[len(r) for r in full]})")
    t, sz = tg(s), s.snapshot("target_sizes") or {}
    keys = [k for k in t if k == "workspace:search" or k.startswith(("photos:view", "photos:scrub", "photos:title", "photos:tab", "photos:folder"))]
    first = full[0][0][0]
    keys.append(f"photos:tile:{first}")
    print(f"ALIGN {b} {w}: " + "; ".join(f"{k} c={t.get(k)} sz={sz.get(k)}" for k in sorted(keys)[:16]), flush=True)
    print(f"ROWX {b} {w}: " + str([[(round(float(t[f'photos:tile:{i}'][0]) - ww / 2), round(ww)) for i, ww, _ in r] for r in full]), flush=True)
    s.shot(f"c181e-{b}-{w}")


def smoke(s, b):
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2)
    s.pg.mouse.move(700, 450); s.pg.mouse.wheel(0, -20000); time.sleep(1.5)
    t0 = tg(s).get("photos:tile:0")
    if not check(t0 is not None, f"{b}: tile 0 has a target"):
        return
    x, y = float(t0[0]), float(t0[1])
    s.pg.mouse.move(x, y); s.pg.mouse.wheel(0, 400); time.sleep(1.5)
    t1 = tg(s).get("photos:tile:0")
    check(t1 is None or float(t1[1]) != y, f"{b}: wheel scrolls the grid")
    s.pg.mouse.move(x, y); s.pg.mouse.wheel(0, -2000); time.sleep(1.5)
    t0 = tg(s).get("photos:tile:0")
    s.pg.mouse.click(float(t0[0]), float(t0[1])); time.sleep(2)
    check(bool(s.snapshot("home.photos.viewer")), f"{b}: clicking a picture opens it")
    s.pg.keyboard.press("Escape"); time.sleep(1)
    check(not s.snapshot("home.photos.viewer"), f"{b}: Escape closes the viewer")
    # Typing: the top search box takes text and Photos starts searching; clearing it brings the grid back.
    n0 = s.snapshot("home.photos.count")
    sb = tg(s).get("workspace:search")
    if check(sb is not None, f"{b}: search box has a target"):
        s.pg.mouse.click(float(sb[0]), float(sb[1])); time.sleep(0.8)
        s.pg.keyboard.type("zzqq", delay=60); time.sleep(2)
        check(s.snapshot("home.photos.searching") is True, f"{b}: typing in the search box starts a search")
        for _ in range(4):
            s.pg.keyboard.press("Backspace")
        time.sleep(2)
        check(not s.snapshot("home.photos.searching") and s.snapshot("home.photos.count") == n0, f"{b}: clearing the search brings back {n0} pictures")


def mockup(s, b):
    # Mockup frame F7 at the same window width, for the side-by-side (mockup | live).
    import pathlib
    for w in (1280, 960, 640):
        s.pg.set_viewport_size({"width": w, "height": 800})
        s.pg.goto(pathlib.Path("mockup.html").resolve().as_uri()); time.sleep(1)
        f = s.pg.locator(".frame", has_text="F7 Library")
        check(f.count() == 1, f"{b} mockup: frame F7 found")
        f.first.screenshot(path=f"shots/c181e-mock-{b}-{w}.png")
        hs = s.pg.evaluate("""() => { const f=[...document.querySelectorAll('.frame')].find(x=>x.textContent.includes('F7 Library'));
          return [...f.querySelectorAll('.app')].map(a=>({w:Math.round(a.getBoundingClientRect().width), rows:[...a.querySelectorAll('.rowpics')].map(r=>[r.children.length, Math.round(r.getBoundingClientRect().height)])})) }""")
        print(f"MOCK {b} {w}: {hs}", flush=True)


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            s.open("drive", tab="photos")
            measure(s, b, 1280, 165.0, 200.0, (3.0, 5.0))
            measure(s, b, 960, 165.0, 200.0, (2.0, 3.5))
            # 640: unchanged from production (the middle size, ROW_MIDDLE 118 -> about 105-118 shown).
            measure(s, b, 640, 95.0, 125.0)
            smoke(s, b)
            mockup(s, b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181e", extra={"mockup.html": open(os.path.expanduser("~/.cache/mockups/card181-photos/mockup.html"), "rb").read()}, shots_to=os.path.expanduser("~/.cache/starbase-shots/a181e")))
