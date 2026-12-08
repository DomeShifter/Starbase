#!/usr/bin/env python3
# Last updated: 2026-12-08 (--method drawn = app-side timestamps, default; --method poll = old S0 16 ms poll; listing = plain api/files; t50 threshold 12)
"""Card 312 S0: the ONE Photos speed measurement, same script/seed before and after every slice.
Run through the kit (CT105 only):  TESTN=<kept server> SBK_SKIP_UP=1 BOX=ct105 starbase-browser-kit run photos-speed-<label> starbase-photos-speed.py --label main --series L
  --series L: browser runs (whole library + Big500; 5 cold + 5 warm each) + server runs (a)(b)(c) on 300 thumbnails of Photos12k
  --series P: server runs (a)(c) on Big500 only (the prod-shaped server, STORE_LIKE_PROD=1)
  --selftest: dry refusals (non-CT105 base, box, seed, fake cargo) without a browser.
One JSON line per run -> stdout lines 'M {...}' (the launcher appends them to starbase-plans/card312-measurements.jsonl)."""
import os, sys, json, time, argparse, statistics, subprocess, threading, urllib.request, urllib.parse, http.cookiejar

NEED = 12  # Big500 has one picture per day so only ~3 tiles fit a screen: its threshold is 3. 1280x900 shows only ~14 tiles (220 px each), so spec "t50" cannot be reached: t50_ms = time until 12 previews are drawn
BUILD_PROCS = {"cargo", "rustc", "trunk", "wasm-opt"}

def busy():
    """Why the box is not quiet, or ''. Own measuring servers are docker containers, not these names."""
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                c = open(f"/proc/{p}/comm").read().strip()
            except OSError:
                continue
            if c in BUILD_PROCS and os.environ.get("SB_FAKE_PROC_OK") != "1":
                return f"{c} (pid {p}) is running"
    l = float(open("/proc/loadavg").read().split()[0])
    return f"load average {l} > 4" if l > 4 else ""

def gate(wait_min):
    end = time.time() + wait_min * 60
    if wait_min == 0: end = 0
    while True:
        why = busy()
        if not why: return
        if time.time() > end: sys.exit(f"REFUSED (load gate): {why}; nothing recorded")
        print(f"waiting for a quiet box (max {wait_min} min): {why}", flush=True)
        time.sleep(20)

def guard(a, base):
    if not os.path.isdir("/srv/build"): sys.exit("REFUSED: not CT105 (timing runs stay on CT105)")
    if os.environ.get("BOX", "ct105") != "ct105": sys.exit("REFUSED: box must be ct105")
    if a.seed != "photos12k": sys.exit("REFUSED: seed must be photos12k")
    if not base.startswith("http://localhost:"): sys.exit("REFUSED: base is not a local test-server forward")

def pct(v, p):
    v = sorted(v); return v[max(0, min(len(v) - 1, int(round(p / 100 * len(v) + 0.5)) - 1))] if v else None

class Api:
    def __init__(s, base):
        s.base = base; cj = http.cookiejar.CookieJar(); s.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(cj))
        s.req("POST", "api/login", json.dumps({"username": "ada", "password": "adapassword"}).encode())
    def req(s, m, path, body=None):
        r = urllib.request.Request(f"{s.base}/{path}", data=body, method=m, headers={"Content-Type": "application/json"})
        with s.op.open(r, timeout=120) as f: return f.read()
    def timed(s, path):
        t = time.perf_counter(); s.req("GET", path); return (time.perf_counter() - t) * 1000

def server_runs(a, base, meta):
    api = Api(base); q = urllib.parse.quote
    folder = "ada/Photos12k/Big500" if a.series == "P" else "ada/Photos12k"
    pics = json.loads(api.req("GET", f"api/photos?folder={q(folder)}&all=1&sort=taken&limit=400"))
    items = pics if isinstance(pics, list) else pics.get("items") or pics.get("photos") or []
    ids = [(i["id"], i.get("v")) for i in items if i.get("id")][:300]
    if len(ids) < 300: sys.exit(f"INVALID: only {len(ids)} listed pictures (need 300): seed missing")
    url = lambda i, v: f"api/photos/thumb/{i}/256" + (f"?v={v}" if v else "")
    for i, v in ids: api.req("GET", url(i, v))  # warm the server's cache; the timed passes use the browser-shaped (v=) URL
    res = {}
    t = [api.timed(url(i, v)) for i, v in ids]; res["a_one_at_a_time"] = t
    from concurrent.futures import ThreadPoolExecutor
    def par():
        with ThreadPoolExecutor(12) as ex: return list(ex.map(lambda x: api.timed(url(*x)), ids))
    res["b_12_at_once"] = par() if a.series == "L" else None
    stop = threading.Event(); n = [0]
    def lister():
        a2 = Api(base)
        while not stop.is_set():
            a2.req("GET", "api/files"); n[0] += 1; time.sleep(0.05)
    th = threading.Thread(target=lister); th.start()
    try: res["c_12_at_once_with_listing"] = par()
    finally: stop.set(); th.join()
    for k, v in res.items():
        if v: print("M " + json.dumps({**meta, "kind": "server", "run": k, "p50_ms": pct(v, 50), "p95_ms": pct(v, 95), "max_ms": max(v), "n": len(v), "listings": n[0] if k.startswith("c") else None}), flush=True)

def hook(page, expr):
    return json.loads(page.evaluate(f"starsheets.wait({expr})")).get("ok") or {}

def browser_runs(a, s, meta):
    from starbase_browser import _login, _store_js
    for view in ("all", "big500"):
        for mode in ("cold", "warm"):
            if a.only and a.only != f"{view}-{mode}": continue
            ctx = None
            for n in range(a.runs):
                if not a.allow_busy: gate(a.wait_quiet)
                print(f'phase: run {n} {view}-{mode} start', flush=True)
                if mode == "cold" or ctx is None:
                    ctx = s.browser.new_context(color_scheme="dark", viewport={"width": 1280, "height": 900}, device_scale_factor=1)
                    ctx.add_init_script(_store_js(True)); _login(ctx, s.base, "ada", "adapassword")
                page = ctx.new_page() if mode == "cold" else (ctx.pages[0] if ctx.pages else ctx.new_page())
                listing = []
                page.on("response", lambda r, L=listing: L.append((r.url, r.headers.get("content-length"), time.time())) if "api/photos?" in r.url or "api/photos&" in r.url else None)
                t0 = time.time()
                (page.reload() if (mode == "warm" and page.url.startswith("http")) else page.goto(s.base + "/?test"))
                print("  waiting for window.starsheets (60 s max)", flush=True); page.wait_for_function("window.starsheets", timeout=60000)
                hook(page, "starsheets.run('home:photos',{on:true})")
                if view == "big500":
                    hook(page, "starsheets.run('home:photos:folder',{path:'ada/Photos12k/Big500'})")
                if getattr(a, "uploads", 0) or getattr(a, "at_once", 0):  # S2 only: compare limits with ONE web build
                    hook(page, "starsheets.run('home:photos:set_limits',{uploads:%d,at_once:%d})" % (a.uploads or 0, a.at_once or 0))
                hook(page, "starsheets.run('home:photos:reset_stats',{})")
                t50 = tfirst = None
                need = 3 if view == 'big500' else NEED
                if a.method == "poll":  # old method (S0): polls every 16 ms; the polling itself delays the first screen by ~400 ms
                    while time.time() - t0 < 120:
                        on = (hook(page, "starsheets.state()").get("home") or {}).get("photos", {}).get("textures", {}).get("onscreen", 0)
                        if on >= 1 and tfirst is None: tfirst = (time.time() - t0) * 1000
                        if on >= need: t50 = (time.time() - t0) * 1000; break
                        time.sleep(0.016)
                    if t50 is None: print(f"INVALID: only {on} previews on screen after 120 s ({view} {mode})"); sys.exit(3)
                else:  # new method (card 312 measuring fix): the app stamps the moment each preview is drawn; read ONCE, no polling while loading
                    time.sleep(3.0)
                    while True:
                        drawn = (hook(page, "starsheets.state()").get("home") or {}).get("photos", {}).get("textures", {}).get("drawn_at") or []
                        if len(drawn) >= need or time.time() - t0 > 120: break
                        time.sleep(1.0)
                    if len(drawn) < need: print(f"INVALID: only {len(drawn)} previews drawn after 120 s ({view} {mode})"); sys.exit(3)
                    # the browser's clock and this script's clock are the same machine (the kit runs the script on CT105)
                    tfirst = drawn[0] - t0 * 1000; t50 = drawn[need - 1] - t0 * 1000
                    if not (0 < t50 < 120000): print(f"INVALID: drawn_at {t50} ms is outside the run (clock?)"); sys.exit(3)
                for _ in range(20): page.mouse.move(640, 450); page.mouse.wheel(0, 600); time.sleep(0.1)
                time.sleep(1.5)
                ph = (hook(page, "starsheets.state()").get("home") or {}).get("photos", {})
                tx, rq = ph.get("textures", {}), ph.get("requests", {})
                bytes_ = sum(int(b or 0) for _, b, _ in listing)
                print("M " + json.dumps({**meta, "kind": "browser", "view": view, "mode": mode, "run": n, "t50_ms": round(t50), "t_first_ms": round(tfirst or -1),
                      "listing_bytes": bytes_, "listing_ms": round((listing[-1][2] - t0) * 1000) if listing else None, "load_end": busy() or open("/proc/loadavg").read().split()[0],
                      "max_uploads_frame": tx.get("max_uploads_frame"), "frames_over_budget": tx.get("frames_over_budget"), "onscreen_end": tx.get("onscreen"),
                      "requests": tx.get("requests"), "asking": tx.get("asking"), "gap_ms_p95": rq.get("gap_ms_p95"), "gap_ms_max": rq.get("gap_ms_max"),
                      "underfilled_frames": rq.get("underfilled_frames")}), flush=True)
                if mode == "cold": ctx.close()
            if ctx and mode == "warm": ctx.close()

def selftest():
    """Dry: every refusal must fire, no browser, no server. Needs CT105 (/srv/build) for the guard cases."""
    import types, shutil, tempfile
    bad = 0
    def refuses(name, fn, word):
        nonlocal bad
        try: fn(); print(f"FAIL {name}: no refusal"); bad += 1
        except SystemExit as e:
            ok = word in str(e.code); print(("PASS " if ok else "FAIL ") + f"{name}: {e.code}"); bad += (not ok)
    A = lambda **k: types.SimpleNamespace(**{"seed": "photos12k", **k})
    ct105 = os.path.isdir("/srv/build")
    if ct105:
        refuses("non-ct105 base URL", lambda: guard(A(), "http://192.168.178.100:3006"), "not a local")
        os.environ["BOX"] = "fw16"; refuses("box fw16", lambda: guard(A(), "http://localhost:3101"), "box must be ct105"); os.environ.pop("BOX")
        refuses("seed other", lambda: guard(A(seed="x"), "http://localhost:3101"), "seed must be")
    else:
        refuses("not CT105", lambda: guard(A(), "http://localhost:3101"), "not CT105")
    d = tempfile.mkdtemp(); fake = os.path.join(d, "cargo"); shutil.copy(shutil.which("sleep"), fake)
    pr = subprocess.Popen([fake, "60"])
    try:
        time.sleep(0.3); w = busy(); ok = "cargo" in w; print(("PASS " if ok else "FAIL ") + f"fake cargo seen by load gate: {w!r}"); bad += (not ok)
        os.environ["SB_WAIT_SECS"] = "0"
        refuses("gate refuses with fake cargo", lambda: gate(0), "load gate")
    finally:
        pr.kill(); pr.wait(); shutil.rmtree(d, ignore_errors=True)
    print(f"PHOTOS-SPEED SELFTEST {'PASS' if not bad else 'FAIL'}"); sys.exit(1 if bad else 0)

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--label", required=True); ap.add_argument("--series", choices="LP", default="L")
    ap.add_argument("--seed", default="photos12k"); ap.add_argument("--commit", default=""); ap.add_argument("--wait-quiet", type=float, default=30)
    ap.add_argument("--uploads", type=int, default=0); ap.add_argument("--at-once", dest="at_once", type=int, default=0)
    ap.add_argument("--method", choices=["drawn", "poll"], default="drawn"); ap.add_argument("--runs", type=int, default=5); ap.add_argument("--only", default="")
    ap.add_argument("--allow-busy", action="store_true", help="measure even if CT105 is busy; load is recorded in every line"); ap.add_argument("--selftest", action="store_true"); a = ap.parse_args()
    if a.selftest: selftest()
    base = os.environ.get("SBK_BASE", "")
    meta = {"label": a.label, "commit": a.commit, "series": a.series, "testn": os.environ.get("TESTN"), "box": "ct105", "profile": "debug", "method": a.method, "uploads": a.uploads or None, "at_once": a.at_once or None, "at": time.strftime("%FT%TZ", time.gmtime())}
    print('phase: guard', flush=True); guard(a, base); print('phase: load gate', flush=True); (gate(a.wait_quiet) if not a.allow_busy else print('load gate skipped (--allow-busy), load', open('/proc/loadavg').read().split()[0], flush=True)); print('phase: gate passed', flush=True); meta["load_start"] = open("/proc/loadavg").read().split()[0]
    if a.series == "P":
        server_runs(a, base, meta); return
    from starbase_browser import session
    print('phase: opening browser session', flush=True)
    with session(verify_theme=False) as s:
        print('phase: session open', flush=True)
        meta["chromium"] = s.browser.version
        if not a.only: server_runs(a, s.base, meta)
        browser_runs(a, s, meta)
main()
