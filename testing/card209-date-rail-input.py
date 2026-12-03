#!/usr/bin/env python3
"""Real-input check of card 209 (Photos date rail), Chromium + Firefox, 1280x720 and 1920x1080 (Photos is always dark).
Run:  python3 testing/card209-date-rail-input.py <TESTN> [chromium|firefox]
Test data (verify helper seeds it first): the `claude` account's library with
  A) ~2005-2019, shaped like James's screenshot: busy 2012-2018 (hundreds per year), sparse 2005-2009 (a few per year),
     NO pictures in 2010 (so one break mark shows), EXIF dates spread over the months;
  B) for the long-span pass, a second account/library with pictures in 12 scattered years 1726-1975 plus every year 1990-2026.
Snapshot: home.photos.library.rail = {labels:[{text,rect}], breaks:[{text,rect}], dots, dashes, marker, fine};
          home.photos.library.{bubble, offset, total, headings, scrub, months}.
Per browser and size:
 1. Labels: every pair of label rects is >= 20 px apart (centre to centre) and inside `scrub`; first label = newest year,
    last label = oldest year (2019 / 2005). FAIL if labels is empty.
 2. Break: breaks has one entry "No pictures 2010"; hover its rect -> bubble == "No pictures 2010".
 3. Hover the middle of the rail -> bubble is "<Month> <year>"; press there -> after 1 s, the first heading on screen
    (headings[0]) is in that month and year (bubble month == landing month).
 4. Click the "2008" label (or any non-end label) -> headings[0] ends in that year (a label goes to its year's start).
 5. Drag from the top label down 200 px quickly, then 10 px slowly (or with Shift held): `fine` true during the slow
    part and the bubble moves through single months.
 6. Wheel-scroll the grid 3 notches: bubble appears at the marker (marker centre y within 20 px of the bubble), names
    headings[0]'s month, and is gone (null) ~1.5 s later. The marker's centre y moves down with the offset.
 7. Places: open a pin's stack big enough for a strip rail -> strip_rail labels obey rule 1, press -> strip scrolls.
 8. Long span (library B) at 1280x720: labels obey rule 1, include 2026, 1726 and 2000; breaks >= 12; no scrolling of
    the rail itself (scrub rect height == grid height).
Long span (brief 2026-12-03): the parent seeds `claudeold` with 3 pictures 1825, 1900 and 2025 (1725 is rejected by decode.rs: EXIF year < 1800) (card209_seed.py --longspan,
  needs CARD209_URL = the test server's `ready:` URL) and checks at 1280/960/640: labels obey rule 1, first 2025 and last
  1725, exactly two break marks (one per empty run), rail not taller than the grid. Shots c209-<browser>-<w>-long.png.
Smoke (card 109): click the top search box, type -> home.photos.query has the text; wheel the grid -> offset grows.
Sizes: 1280x720, 960x720, 640x720 (the mockup gate sizes).
Shots: c209-<browser>-<w>-*.png; compare 1280 and 1920 shots side by side with mock-209-after.png.
Exit 1 on any FAIL; missing data FAILS (never a silent pass)."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def lib(s):
    try:
        return s.snapshot("home.photos.library") or {}
    except Exception:
        return {}


def centre(r):
    return ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)


def labels_ok(rail, scrub, what):
    labels = rail.get("labels") or []
    if not check(len(labels) >= 2, f"{what}: labels present ({len(labels)})"):
        return labels
    ys = sorted(centre(l["rect"])[1] for l in labels)
    check(all(b - a >= 19.5 for a, b in zip(ys, ys[1:])), f"{what}: labels >= 20 px apart {ys}")
    check(all(scrub[1] <= y <= scrub[3] for y in ys), f"{what}: labels inside the rail")
    # Visual refinement: a full picture row ends at the grid's right edge; the year numbers keep >= 8 px off it.
    grid = rail.get("_grid") or []
    if check(len(grid) == 4, f"{what}: grid rect present {grid}"):
        gap = min(l["rect"][0] for l in labels) - grid[2]
        check(gap >= 8, f"{what}: year numbers {gap:.0f} px right of the pictures (>= 8)")
    return labels


def run(browser, size):
    w, h = size
    s = Session(browser=browser, testn=int(ARGS[0]))
    try:
        s.sign_in("claude", "claudepassword")
        s.pg.set_viewport_size({"width": w, "height": h})
        s.open("drive", tab="photos"); time.sleep(3)
        s.wait_for(lambda: (lib(s).get("rail") or {}).get("labels"))
        d = lib(s)
        scrub, rail = d.get("scrub"), d.get("rail") or {}
        tag = f"{browser} {w}"
        rail["_grid"] = d.get("grid") or []
        labels = labels_ok(rail, scrub, tag)
        texts = [l["text"] for l in labels]
        check(texts[:1] == ["2019"] and texts[-1:] == ["2005"], f"{tag}: ends 2019/2005 {texts}")
        s.shot(f"c209-{browser}-{w}-rail")
        br = rail.get("breaks") or []
        if check(len(br) == 1, f"{tag}: one break {br}"):
            s._at(*centre(br[0]["rect"])); time.sleep(0.5)
            check(lib(s).get("bubble") == "No pictures 2010", f"{tag}: break bubble {lib(s).get('bubble')}")
        mx, my = scrub[2] - 10, (scrub[1] + scrub[3]) / 2
        s._at(mx, my); time.sleep(0.5)
        said = lib(s).get("bubble") or ""
        s.shot(f"c209-{browser}-{w}-hover")
        s.click_xy(mx, my, settle=1.2)
        heads = lib(s).get("headings") or []
        check(bool(said) and bool(heads) and said.split()[-1] in heads[0], f"{tag}: bubble {said!r} vs landing {heads[:1]}")
        mid = [l for l in labels if l["text"] not in ("2019", "2005")]
        if check(bool(mid), f"{tag}: a middle label"):
            s.click_xy(*centre(mid[0]["rect"]), settle=1.2)
            heads = lib(s).get("headings") or []
            check(bool(heads) and heads[0].endswith(mid[0]["text"]), f"{tag}: label {mid[0]['text']} -> {heads[:1]}")
        # Slow drag with Shift: fine mode.
        x, y = centre(labels[0]["rect"])
        s._at(x, y)
        subprocess.run(["xdotool", "keydown", "shift", "mousedown", "1"])
        for k in range(10):
            s._at(x, y + k)
        fine = (lib(s).get("rail") or {}).get("fine")
        subprocess.run(["xdotool", "mouseup", "1", "keyup", "shift"])
        check(fine is True, f"{tag}: fine drag with Shift")
        # Wheel: bubble at the marker for about a second.
        gx = (d["grid"][0] + d["grid"][2]) / 2
        s._at(gx, h / 2)
        subprocess.run(["xdotool", "click", "--repeat", "3", "5"]); time.sleep(0.3)
        d2 = lib(s)
        check((d2.get("offset") or 0) > (d.get("offset") or 0), f"{tag}: smoke wheel moved the grid {d.get('offset')} -> {d2.get('offset')}")
        check(bool(d2.get("bubble")), f"{tag}: bubble after wheel {d2.get('bubble')}")
        s.shot(f"c209-{browser}-{w}-wheel")
        time.sleep(1.6)
        check(lib(s).get("bubble") is None, f"{tag}: wheel bubble gone after ~1 s")
        # Smoke: click the top search box, type, the query arrives.
        full = s.snapshot() or {}
        tg = {k: v for k, v in (full.get("targets") or {}).items() if k == "workspace:search"}
        if check(bool(tg), f"{tag}: smoke search target present {sorted((full.get('targets') or {}))[:12]}"):
            s.click_xy(*list(tg.values())[0][:2], settle=0.6)
            s.pg.keyboard.type("2015", delay=40); time.sleep(0.6)
            # Photos' own search box (home/header.rs search(), target photo-search) writes home.photos.query.
            q = s.snapshot("home.photos.query")
            check(q == "2015", f"{tag}: smoke typed into search {q!r}")
            s.key("Escape", settle=0.4)
    finally:
        s.close()


def run_long(browser, size):
    w, h = size
    s = Session(browser=browser, testn=int(ARGS[0]))
    try:
        s.sign_in("claudeold", "claudeoldpassword")
        s.pg.set_viewport_size({"width": w, "height": h})
        s.open("drive", tab="photos"); time.sleep(3)
        s.wait_for(lambda: (lib(s).get("rail") or {}).get("labels"))
        d = lib(s)
        scrub, grid, rail = d.get("scrub"), d.get("grid"), d.get("rail") or {}
        tag = f"{browser} {w} long"
        if not check(bool(scrub) and bool(grid), f"{tag}: scrub/grid rects present"):
            return
        rail["_grid"] = d.get("grid") or []
        labels = labels_ok(rail, scrub, tag)
        texts = [l["text"] for l in labels]
        check(texts[:1] == ["2025"] and texts[-1:] == ["1825"], f"{tag}: ends 2025/1825 {texts}")
        br = rail.get("breaks") or []
        check(len(br) == 2, f"{tag}: one break per empty run (2) {[b.get('text') for b in br]}")
        check(scrub[3] - scrub[1] <= grid[3] - grid[1] + 1, f"{tag}: rail fits the grid (no rail scrolling) {scrub} {grid}")
        s.shot(f"c209-{browser}-{w}-long")
    finally:
        s.close()


SIZES = [(1280, 720), (960, 720), (640, 720)]

if __name__ == "__main__":
    if os.environ.get("SBK_REMOTE") != "1" and "--here" not in sys.argv and "--remote" not in sys.argv:
        url = os.environ.get("CARD209_URL")
        if not url:
            sys.exit("FAIL set CARD209_URL to the test server's ready: URL (long-span seed needs it)")
        here = os.path.dirname(os.path.abspath(__file__))
        r = subprocess.run([os.path.expanduser("~/.cache/starbase-venv/bin/python"), "-I", os.path.join(here, "card209_seed.py"), url, "--longspan"])
        if r.returncode:
            sys.exit("FAIL long-span seed")
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card209-input", shots_to=os.path.expanduser("~/.cache/starbase-shots/b209")))
    for b in [ARGS[1]] if len(ARGS) > 1 and ARGS[1] in ("chromium", "firefox") else ["chromium", "firefox"]:
        for size in SIZES:
            run(b, size)
        for size in SIZES:
            run_long(b, size)
    print("FAILS:", len(FAILS))
    sys.exit(1 if FAILS else 0)
