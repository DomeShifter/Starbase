#!/usr/bin/env python3
# Last updated: 2026-12-03T10:41:30Z
"""Card 191 real input: big libraries scroll smoothly (Chromium + Firefox, dark).

Run once per build (main, then the PR; same sizes) and compare the printed FRAMES lines:
    ~/.claude/tools/starbase-browser-kit run c191 testing/card191-big-libraries-input.py C191_PICS=18000 C191_FILES=5000
(settings are script arguments: the kit does not forward the environment). Small dry run first: C191_PICS=300 C191_FILES=300.
C191_BUILD=main on a main build (skips the PR-only counters).

Seeds ONCE per server as the test owner `ada` (both browsers reuse it):
unique tiny JPEGs (one canvas JPEG plus unique trailing bytes, so Photos does not dedup them) in
ada/c191-pics, and small text files in ada/c191-big. Then per browser:
 1. Photos library (dated view): frame times (requestAnimationFrame gaps, median and p95 ms) idle
    for 2 s and while wheel-scrolling 60 steps; the layout key does not change while idle.
 2. Flat grid (the picture folder in My Files view): idle frames add no `flat_builds`; a window
    resize adds at least one; frame times idle and scrolling.
 3. Drive, folder c191-big: `drive_rows_drawn` < 200 while it holds thousands; frame times idle
    and scrolling; click a row, Shift+click six rows on: a range is selected.
 4. Typing "f01" in Drive: frame times while typing.
Prints `FRAMES <where> <browser> scroll median=.. p95=.. idle median=.. p95=..`. Exit 1 on any FAIL.
"""
import random
import base64, json, os, sys, time
from urllib.parse import quote
from starbase_browser import session

# The kit forwards script ARGS, not the environment: `C191_PICS=300 C191_FILES=300` may be given as arguments.
for _a in sys.argv[1:]:
    if _a.startswith("C191_") and "=" in _a:
        os.environ[_a.split("=", 1)[0]] = _a.split("=", 1)[1]

PICS = int(os.environ.get("C191_PICS", "18000"))
BUILD = os.environ.get("C191_BUILD", "pr")  # "main": the counters below do not exist there; only FRAMES are compared
BROWSERS = os.environ.get("C191_BROWSERS", "chromium firefox").split()
OWNER = "ada"  # the test server's seeded owner: seeded ONCE per server, both browsers reuse it (the kit recreates `claude`)
FILES = int(os.environ.get("C191_FILES", "5000"))
ALBUM = "c191-all"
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
  const f = t => { d.push(t - last); last = t; if (t < end) (window.__c191raf || requestAnimationFrame)(f);
    else { d.sort((a, b) => a - b); res([d[Math.floor(d.length / 2)] || 0, d[Math.floor(d.length * 0.95)] || 0, d.length]); } };
  (window.__c191raf || requestAnimationFrame)(f); })"""


# Work per frame: how long the app's own animation-frame callback ran (egui runs and paints in it). With
# redraw-on-demand an idle page has few frames, so gaps are not costs: the work time is the card's measure.
WORK_JS = """() => { if (window.__c191raf) { window.__c191w = []; return; } window.__c191w = []; const raf = window.requestAnimationFrame.bind(window);
  window.__c191raf = raf; window.requestAnimationFrame = cb => raf(t => { const a = performance.now(); try { cb(t); }
    finally { window.__c191w.push(performance.now() - a); } }); }"""
WORK_READ = """() => { const d = window.__c191w.slice().sort((a, b) => a - b);
  return [d[Math.floor(d.length / 2)] || 0, d[Math.floor(d.length * 0.95)] || 0, d.length, d[d.length - 1] || 0]; }"""


def frames(page, ms, during=None):
    """(median, p95, count) frame gap in ms over `ms` + (median, p95, count, max) work per app frame;
    `during` runs meanwhile (wheel, typing)."""
    page.evaluate(WORK_JS)
    h = page.evaluate_handle(f"window.__c191 = ({FRAME_JS})({int(ms)})")
    if during:
        during()
    h.dispose()
    gaps = page.evaluate("async () => await window.__c191")
    return gaps + page.evaluate(WORK_READ)


def report(where, b, scroll, idle):
    print(f"FRAMES {where} {b} scroll median={scroll[0]:.1f} p95={scroll[1]:.1f} n={scroll[2]} "
          f"idle median={idle[0]:.1f} p95={idle[1]:.1f} n={idle[2]} | WORK scroll median={scroll[3]:.1f} p95={scroll[4]:.1f} "
          f"max={scroll[6]:.1f} frames={scroll[5]} idle median={idle[3]:.1f} p95={idle[4]:.1f} max={idle[6]:.1f} frames={idle[5]}",
          flush=True)
    check(idle[6] <= 16.0, f"{b} {where}: no idle frame over 16 ms of work (max {idle[6]:.1f})")


def wheel(p, dy, n=60):
    return lambda: [(p.mouse.wheel(0, dy), time.sleep(0.05)) for _ in range(n)]


def pr_only(what):
    """Counters added by this PR: on main they are absent, so the check is reported as not run (never passed)."""
    if BUILD == "main":
        print("SKIP (main build, no counter) " + what, flush=True)
        return False
    return True


def login_owner(s):
    r = s.ctx.request.post(s.base + "/api/login", data=json.dumps({"username": OWNER, "password": "adapassword"}),
                           headers={"content-type": "application/json"})
    assert r.status == 200, f"login {OWNER}: {r.status}"


def ready_count(r, base):
    res = r.get(base + "/api/photos?folder=" + quote(OWNER + "/c191-pics") + "&sub=1&sort=taken")
    if res.status == 404:  # Photos not switched on for the folder yet (before the first seed): nothing ready
        return 0
    assert res.status == 200, f"photos list: {res.status}"
    body = res.json()
    assert "photos" in body, f"photos list has no 'photos' key: {list(body)[:8]}"
    return sum(1 for p in body["photos"] if p.get("state") == "ready")


def seed(s):
    r = s.ctx.request
    if ready_count(r, s.base) >= PICS:
        print(f"seed: reusing {PICS} pictures already on this server", flush=True)
        return
    for name in ("c191-pics", "c191-big"):
        mk = r.post(s.base + "/api/folders?path=" + OWNER + "&name=" + quote(name))
        assert mk.status in (200, 201, 409), f"make folder {name}: {mk.status}"
    base = base64.b64decode(s.page.evaluate("""() => { const c = document.createElement('canvas'); c.width = 64; c.height = 48;
      const x = c.getContext('2d'); x.fillStyle = '#4a7'; x.fillRect(0, 0, 64, 48); x.fillStyle = '#fff'; x.fillRect(8, 8, 20, 12);
      return c.toDataURL('image/jpeg', 0.8).split(',')[1]; }"""))
    t, ok = time.time(), 0
    jobs = [(OWNER + "/c191-pics", f"p{i:05d}.jpg", base64.b64encode(base + f"c191-{i}".encode()).decode()) for i in range(PICS)]
    jobs += [(OWNER + "/c191-big", f"f{i:05d}.txt", base64.b64encode(f"file {i}\n".encode()).decode()) for i in range(FILES)]
    # Uploads run in the page, 8 at a time, each retried up to 3 times (one by one took ~10/s and one POST stalled 30 s).
    s.page.goto(s.base + "/", wait_until="commit")  # same origin, so the in-page fetch carries the owner's session
    up = """async (jobs) => { let ok = 0, bad = [], last = '';
      const one = async ([folder, name, b64]) => { const data = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
        for (let k = 0; k < 3; k++) { try { const ctl = new AbortController(); const tm = setTimeout(() => ctl.abort(), 60000);
          const r = await fetch(`/api/files?folder=${encodeURIComponent(folder)}&name=${encodeURIComponent(name)}&as_is=1`,
            {method: 'POST', body: data, headers: {'content-type': 'application/octet-stream'}, signal: ctl.signal});
          clearTimeout(tm); if (r.status === 200 || r.status === 201) { ok++; return; } last = 'HTTP ' + r.status; } catch (e) { last = String(e); } }
        bad.push(name + ':' + last); };
      let i = 0; await Promise.all(Array.from({length: 8}, async () => { while (i < jobs.length) await one(jobs[i++]); }));
      return [ok, bad.slice(0, 5)]; }"""
    for c in range(0, len(jobs), 1000):
        # A fresh page per batch: in the 18k run every fetch failed ("Failed to fetch") from upload ~16,365 on in one
        # long-lived Chromium page, while the server still took uploads (curl 201).
        s.page.goto(s.base + "/api/me", wait_until="commit")
        n, bad = s.page.evaluate(up, jobs[c:c + 1000])
        ok += n
        print(f"seed: {c + len(jobs[c:c + 1000])}/{len(jobs)} sent, {ok} ok, failed e.g. {bad}, {time.time() - t:.0f} s", flush=True)
    check(ok == len(jobs), f"seeded {ok}/{len(jobs)} files in {time.time() - t:.0f} s")
    en = r.post(s.base + "/api/photos/enable?folder=" + quote(OWNER + "/c191-pics"))
    check(en.status < 300, f"Photos switched on for the picture folder ({en.status})")
    t = time.time()
    check(bool(wait(lambda: ready_count(r, s.base) >= PICS, 3 * 3600)), f"Photos read all {PICS} pictures")
    print(f"seed: Photos read {ready_count(r, s.base)} pictures in {time.time() - t:.0f} s", flush=True)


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
    # Flat grid, opened the way a person does: an album holding the whole library (no day headings).
    albums = lambda: {a["name"]: a for a in ((photos_state(p).get("albums") or {}).get("albums") or [])}
    run(p, "home:photos:tab", tab="albums")
    if (wait(albums, 20) or {}).get(ALBUM, {}).get("count", 0) < PICS:
        if ALBUM not in (albums() or {}):
            run(p, "home:photos:album:new", name=ALBUM)
            check(bool(wait(lambda: ALBUM in albums(), 60)), f"{b}: album {ALBUM} created")
        run(p, "home:photos:tab", tab="photos")
        wait(lambda: photos_state(p).get("count", 0) >= PICS, 120)
        run(p, "home:photos:select", all=True)
        n = len((photos_state(p).get("albums") or {}).get("selected") or [])
        print(f"album: {n} pictures selected", flush=True)
        r = run(p, "home:photos:album:add", album=ALBUM)
        check("err" not in r, f"{b}: pictures added to the album ({r.get('err')})")
        run(p, "home:photos:select", on=False)
        def filled():
            run(p, "home:photos:tab", tab="albums")
            time.sleep(2)
            return albums().get(ALBUM, {}).get("count", 0) >= PICS
        check(bool(wait(filled, 600)), f"{b}: album {ALBUM} holds {PICS} pictures ({albums().get(ALBUM, {}).get('count')})")
    r = run(p, "home:photos:album:open", album=ALBUM)
    opened = wait(lambda: photos_state(p).get("count", 0) >= PICS and not photos_state(p).get("loading"), 180)
    if not check("err" not in r and bool(opened), f"{b}: the album opens as a flat grid ({photos_state(p).get('count')} pictures)"):
        return
    time.sleep(2)
    g = (photos_state(p).get("library") or {}).get("grid") or L["grid"]
    p.mouse.move((g[0] + g[2]) / 2, (g[1] + g[3]) / 2)
    builds = photos_state(p).get("flat_builds")
    idle = frames(p, 2000)
    if pr_only("idle flat grid"):
        check(builds is not None and photos_state(p).get("flat_builds") == builds, f"{b}: an idle flat grid is not rebuilt ({builds})")
    b0 = photos_state(p).get("flat_builds")
    scroll = frames(p, 4000, wheel(p, 400))
    report("photos-flat", b, scroll, idle)
    builds = photos_state(p).get("flat_builds")
    print(f"info {b}: flat layout builds during the scroll: {b0} -> {builds}", flush=True)
    p.set_viewport_size({"width": 1100, "height": 800})
    time.sleep(1.5)
    if pr_only("resize rebuilds flat layout"):
        grew = (photos_state(p).get("flat_builds") or 0) - (builds or 0)
        check(builds is not None and grew >= 1, f"{b}: a resize rebuilds the flat layout (+{grew})")
    p.set_viewport_size({"width": 1300, "height": 900})
    s.shot(f"c191-{b}-flat")


def drive(s, b):
    p = s.page
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=False)
    run(p, "home:folder", path=OWNER + "/c191-big")
    H = wait(lambda: (lambda h: h if len(h.get("files") or []) >= FILES else None)(home(p)), 120)
    if not check(bool(H), f"{b}: Drive shows the big folder ({FILES} files)"):
        return
    # The file list can arrive before the next paint (seen in Chromium at 5,000 files: rows drawn 0, no rects).
    # Nudge the pointer so egui paints, then wait for the first drawn rows before reading the counters.
    def painted():
        p.mouse.move(400 + random.random() * 20, 400)
        h = home(p)
        return h if any(f.get("rect") for f in h.get("files") or []) else None
    H = wait(painted, 60) or H
    if pr_only("only visible rows drawn"):
        n = H.get("drive_rows_drawn")
        check(n is not None and 0 < n < 200, f"{b}: only rows on screen are drawn ({n})")
    shown = [f["rect"] for f in H.get("files") or [] if f.get("rect")]
    if not check(bool(shown), f"{b}: rows on screen have rects"):
        return
    r0 = shown[0]
    p.mouse.move((r0[0] + r0[2]) / 2, (r0[1] + r0[3]) / 2 + 150)
    # tile_rects keep a row's last drawn place (never cleared), so "rows that have ever been drawn" grows when
    # the wheel brings new rows on screen; the first listed row keeps its stale rect and cannot show the move.
    seen = lambda: sum(1 for f in home(p).get("files") or [] if f.get("rect"))
    top = seen()
    idle = frames(p, 2000)
    scroll = frames(p, 4000, wheel(p, 600))
    check(seen() > top, f"{b}: wheel-scrolling brings new rows on screen (rows drawn so far {top} -> {seen()})")
    report("drive-list", b, scroll, idle)
    for _ in range(40):
        p.mouse.wheel(0, -2000)
    time.sleep(0.5)
    shown = [f["rect"] for f in home(p).get("files") or [] if f.get("rect")]
    if check(len(shown) >= 7, f"{b}: rows on screen have rects ({len(shown)})"):
        c = lambda r: ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
        p.mouse.click(*c(shown[0]))
        p.keyboard.down("Shift")
        p.mouse.click(*c(shown[6]))
        p.keyboard.up("Shift")
        time.sleep(0.5)
        sel = home(p).get("selected")
        check(isinstance(sel, int) and sel >= 2, f"{b}: Shift-click selects a range ({sel})")
    sr = (home(p).get("top") or {}).get("search")
    if not check(bool(sr), f"{b}: search box rect in the snapshot"):
        return
    p.mouse.click(sr[0] + sr[2] / 2, sr[1] + sr[3] / 2)
    typing = frames(p, 3000, lambda: p.keyboard.type("f0012", delay=120))
    time.sleep(1.5)
    names = [f.get("name", "") for f in home(p).get("files") or []]
    check(0 < len(names) < FILES and all("f0012" in n for n in names if n.startswith("f")),
          f"{b}: typing f0012 into the search box filters the list ({len(names)} shown)")
    report("drive-search-typing", b, typing, idle)
    s.shot(f"c191-{b}-drive")


def main():
    for b in BROWSERS:
        with session(browser=b) as s:
            login_owner(s)
            seed(s)
            photos(s, b)
            drive(s, b)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS))
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
