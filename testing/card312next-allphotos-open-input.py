#!/usr/bin/env python3
"""Card 312 s312next: how long does "All photos" really take to open on a big library (Firefox AND Chromium).

Measurement only, no product change. NO polling loop in the page (the S0 script's 16 ms starsheets.wait() poll added ~400 ms):
an init script wraps the WebGL texture uploads (a drawn preview = upload of 64..512 px, then the next animation frame), the
WebAssembly compile calls, and a PerformanceObserver notes every /api/photos reply. Python waits a FIXED time and reads the marks ONCE.
All numbers are ms since the navigation started (performance.now() = 0), the same zero a hard reload has; `from_hook` = since the
call that opened Photos (what the app itself costs after the wasm is ready).

Per load (cold = fresh browser context, empty cache = Ctrl+Shift+R; warm = same context, cache filled by an earlier load):
  wasm_dl_ms / wasm_compile_ms   download of the .wasm, then compile+instantiate (wrapped WebAssembly calls)
  wasm_ready_ms                  window.starsheets exists (the hook can be used)
  months_reply_ms / scrubber_ms  reply of api/photos?all=1&months=1 ended / first frame after it (the scrubber is drawn from that list)
  first_tile_ms, tile12_ms       1st and 12th preview drawn (since navigation start); *_from_hook the same since the hook call
Then (cold loads only): a REAL click on the scrubber at the year five years back -> jump_first_ms / jump_12_ms (since the mousedown).
Then the Look-alikes tab -> look_first_ms = first preview drawn after the tab was opened, look_reply_ms = api/photos/lookalikes reply end.
Server side (lock wait, total_ms per request) comes from `docker logs` of the test server: card312next-serverlog.py, run by the lead tool.

Run (kit, test server 38 seeded by SEED_PHOTOS=100k):  TESTN=38 SBK_SKIP_UP=1 SLOT=s312n SB_CARD=312 starbase-browser-kit run c312next testing/card312next-allphotos-open-input.py --browser firefox
  args: --runs 5 (cold and warm each) --browser firefox|chromium (default both) --selftest (one warm load without and one with a 2 s delay on the month list: the meter must show it)
  python3 testing/card312next-allphotos-open-input.py --maths     (no browser: median/IQR/derive maths)
0 loads measured = FAIL (exit 1); a missing mark = INVALID (exit 3), never a pass."""
import json
import math
import os
import statistics
import sys
import time
from pathlib import Path

INIT_JS = r"""
(() => {
  const W = window.__sb312 = {drawn: [], api: [], wasm: {}, down: [], looks_at: null, sizes: {}, thumbs: []};
  const wrap = (proto) => {
    if (!proto) return;
    for (const [name, wi, hi] of [["texImage2D", 3, 4], ["texSubImage2D", 4, 5]]) {
      const orig = proto[name];
      if (!orig) continue;
      proto[name] = function (...a) {
        const r = orig.apply(this, a);
        const w = a[wi], h = a[hi];
        if (typeof w === "number" && typeof h === "number" && w >= 4 && w <= 512 && h >= 4 && h <= 512) {
          requestAnimationFrame(() => W.drawn.push(performance.now())); const k = w + "x" + h; W.sizes[k] = (W.sizes[k] || 0) + 1; }
        return r;
      };
    }
  };
  wrap(window.WebGLRenderingContext && WebGLRenderingContext.prototype);
  wrap(window.WebGL2RenderingContext && WebGL2RenderingContext.prototype);
  for (const fn of ["instantiateStreaming", "compileStreaming", "instantiate", "compile"]) {
    const o = WebAssembly[fn]; if (!o) continue;
    WebAssembly[fn] = function (...a) {
      const t = performance.now(); if (W.wasm.start === undefined) W.wasm.start = t;
      const p = o.apply(this, a);
      return p.then((v) => { W.wasm.end = performance.now(); W.wasm.fn = fn; return v; });
    };
  }
  try {
    new PerformanceObserver((l) => { for (const e of l.getEntries()) {
      if (e.name.includes("/api/photos")) {
        W.api.push({u: e.name.split("/api/")[1], s: e.startTime, e: e.responseEnd, b: e.transferSize});
        if (e.name.includes("months=1")) requestAnimationFrame(() => { W.months_frame = performance.now(); });
      }
      if (e.name.includes("/api/photos/thumb/")) W.thumbs.push(e.responseEnd);
      if (e.name.endsWith(".wasm") && W.wasm.dl_end === undefined) { W.wasm.dl_start = e.startTime; W.wasm.dl_end = e.responseEnd; }
    } }).observe({type: "resource", buffered: true});
  } catch (e) {}
  const of = window.fetch;  // selftest only: a thumb-reply delay (window.__sb312_delay ms) set by a later init script
  window.fetch = function (...a) {
    const u = String(a[0] && a[0].url || a[0]);
    if (window.__sb312_delay && u.includes("/api/photos/thumb/")) return new Promise((r) => setTimeout(r, window.__sb312_delay)).then(() => of.apply(this, a));
    return of.apply(this, a);
  };
  window.addEventListener("mousedown", () => W.down.push(performance.now()), true);
})();
"""


def med(v):
    return statistics.median(v) if v else None


def q(v, p):
    v = sorted(v)
    return v[max(0, min(len(v) - 1, math.ceil(p / 100 * len(v)) - 1))] if v else None


def stats(v):
    return {"median": med(v), "q1": q(v, 25), "q3": q(v, 75), "n": len(v)}


def derive(drawn, hook_ms, k=12, after=None):
    """drawn = frame marks; returns (first, kth) since 0, or since `after` when given (marks at/after it only)."""
    d = sorted(x for x in drawn if after is None or x >= after)
    z = after if after is not None else 0
    return (d[0] - z if d else None), (d[min(k, len(d)) - 1] - z if len(d) >= 1 else None), len(d)


def tile_marks(drawn, thumbs, k=12, after=None):
    """A preview counts as drawn at the first uploaded frame at or after its thumb reply (the 8x8 seed pictures make an upload
    SIZE filter useless). Returns (1st, kth, n) ms since 0 (or since `after`); thumb replies before `after` are ignored."""
    z = after if after is not None else 0
    t = sorted(x for x in thumbs if x >= z)
    d = sorted(drawn)
    out = []
    for x in t[:k]:
        nxt = next((y for y in d if y >= x), None)
        if nxt is not None:
            out.append(nxt - z)
    return (out[0] if out else None), (out[-1] if out else None), len(t)


def maths():
    bad = 0

    def eq(n, got, want):
        nonlocal bad
        ok = got == want
        print(("PASS " if ok else "FAIL ") + f"{n}: {got} (want {want})")
        bad += not ok
    eq("median", med([5, 1, 3, 2, 4]), 3)
    eq("quartiles of 8", (q(list(range(1, 9)), 25), q(list(range(1, 9)), 75)), (2, 6))
    eq("derive since 0", derive([300, 350, 400], 0, 2), (300, 350, 3))
    eq("derive after a click", derive([100, 900, 950, 1000], 0, 2, after=800), (100, 150, 3))
    eq("tile marks", tile_marks([110, 220, 330], [100, 200, 300], 2), (110, 220, 3))
    eq("tile marks after", tile_marks([110, 920, 1030], [100, 900, 1000], 2, after=800), (120, 230, 2))
    eq("derive no marks", derive([], 0, 3), (None, None, 0))
    print(f"CARD312NEXT MATHS {'PASS' if not bad else 'FAIL'}")
    sys.exit(1 if bad else 0)


def one_load(s, base, folder_check, delay_ms=0):
    pg = s.pg
    pg.goto(base + "/?test", wait_until="commit")
    pg.wait_for_function("window.starsheets", timeout=120000)
    ready = pg.evaluate("performance.now()")
    t_hook = pg.evaluate("(() => { const t = performance.now(); starsheets.run('home:photos',{on:true}); return t; })()")
    # Marks are taken by events in the page (not at poll time), so waiting for "12 thumb replies" cannot move them; then a fixed settle.
    try:
        pg.wait_for_function("window.__sb312.thumbs.length >= 12", timeout=90000)
    except Exception:
        pass  # no 12 replies in 90 s: the numbers below say so (None / INVALID), never a pass
    pg.wait_for_timeout(2500)
    W = pg.evaluate("window.__sb312")
    first, t12, n = tile_marks(W["drawn"], W["thumbs"])
    if first is None:
        return None, W, t_hook
    api = W["api"]
    months = next((a for a in api if "months=1" in a["u"]), None)
    wasm = W.get("wasm") or {}
    r = {
        "wasm_dl_ms": round(wasm["dl_end"] - wasm["dl_start"]) if "dl_end" in wasm else None,
        "wasm_compile_ms": round(wasm["end"] - wasm["dl_end"]) if "end" in wasm and "dl_end" in wasm else None,
        "wasm_ready_ms": round(ready),
        "months_reply_ms": round(months["e"]) if months else None,
        "scrubber_ms": round(W["months_frame"]) if W.get("months_frame") else None,
        "first_tile_ms": round(first), "tile12_ms": round(t12),
        "first_tile_from_hook_ms": round(first - t_hook), "tile12_from_hook_ms": round(t12 - t_hook),
        "api_tl": [f"{a['u'].split('&')[0][:34]} {round(a['s'])}-{round(a['e'])}" for a in sorted(api, key=lambda a: a["s"]) if "/thumb/" not in a["u"]][:14],
        "thumbs": n, "sizes": W["sizes"], "hook_at_ms": round(t_hook),
    }
    return r, W, t_hook


def jump_and_looks(s, browser, wrong):
    """cold-load follow-ups: scrubber click five years back, then Look-alikes. Returns a dict."""
    pg = s.pg
    out = {}
    lib = s.snapshot("home.photos.library") or {}
    scrub, rail = lib.get("scrub"), (lib.get("rail") or {})
    labels = [l for l in (rail.get("labels") or []) if str(l.get("text", "")).isdigit()]
    if not scrub or not labels:
        raise RuntimeError(f"INVALID: no scrubber rect/year labels in home.photos.library (scrub={scrub} labels={len(labels)})")
    top = max(int(l["text"]) for l in labels)
    target = [l for l in labels if int(l["text"]) == top - 5] or [min(labels, key=lambda l: abs(int(l["text"]) - (top - 5)))]
    rc = target[0]["rect"]
    x, y = scrub[2] - 10, (rc[1] + rc[3]) / 2
    n0 = len(pg.evaluate("window.__sb312.drawn"))
    s.click_xy(x, y, settle=0.2)
    pg.wait_for_timeout(5000)
    W = pg.evaluate("window.__sb312")
    if not W["down"]:
        raise RuntimeError("INVALID: the scrubber click never reached the page (no mousedown mark)")
    f, k, n = tile_marks(W["drawn"], W["thumbs"], 12, after=W["down"][-1])
    out.update(jump_year=top - 5, jump_first_ms=round(f) if f is not None else None, jump_12_ms=round(k) if k is not None else None, jump_uploads=n)
    # Look-alikes
    s.hook("home:photos:tab", tab="lookalikes")  # opens Duplicates; the Look-alikes sub-tab is clicked below (real click, mousedown = zero)
    pg.wait_for_timeout(3000)
    tab = next((k for k in (s.snapshot("targets") or {}) if k.startswith("tab:Look-alikes")), None)
    if not tab:
        raise RuntimeError("INVALID: no tab:Look-alikes target after opening Duplicates")
    nd = len(pg.evaluate("window.__sb312.down"))
    s.click_text(tab)
    pg.wait_for_timeout(8000)
    t = pg.evaluate("window.__sb312.down")[nd]
    W = pg.evaluate("window.__sb312")
    lk = [a for a in W["api"] if "lookalikes" in a["u"] and a["s"] >= t - 5]
    f, k, n = tile_marks(W["drawn"], W["thumbs"], 12, after=t)
    look = (s.snapshot("home.photos.dups.look") or {})
    out.update(look_first_ms=round(f) if f is not None else None, look_reply_ms=round(lk[0]["e"] - t) if lk else None,
               look_groups=len(look.get("groups") or []), look_uploads=n)
    return out


def run(browser, runs, selftest):
    sys.path.insert(0, str(Path.home() / ".claude/tools"))
    import starbase_ui as U
    from starbase_ui import Session
    rows = []
    shots = os.environ.get("SBK_SHOTS", "shots")

    def new_session():
        s = Session(browser, outdir=shots, theme="dark")
        s.__enter__()
        s.pg.context.add_init_script(INIT_JS)
        s.sign_in("ada")
        s.pg.set_viewport_size({"width": 1280, "height": 900})
        return s

    if selftest:
        s = new_session()
        try:
            base = s.base
            one_load(s, base, None)  # primes the cache
            plain = [one_load(s, base, None)[0] for _ in range(3)]
            s.pg.context.add_init_script("window.__sb312_delay = 2000")
            slow = [one_load(s, base, None)[0] for _ in range(3)]
            if not all(plain) or not all(slow):
                print(f"INVALID: selftest load without marks (plain={[bool(x) for x in plain]} delayed={[bool(x) for x in slow]})")
                sys.exit(3)
            pm, sm = med([x["first_tile_ms"] for x in plain]), med([x["first_tile_ms"] for x in slow])
            d = sm - pm
            print(f"SELFTEST {browser}: first_tile_ms median of 3: plain={pm} with every thumb request delayed 2 s={sm} (delta {d})")
            if d < 1000:
                print("FAIL selftest: the meter did not show the 2 s delay")
                sys.exit(1)
            print("PASS selftest: the meter shows a 2 s delay")
        finally:
            s.__exit__(None, None, None)
        return []
    # cold: a fresh browser each time
    for i in range(runs):
        s = new_session()
        try:
            try:
                st = s.pg.request.get(s.base + "/api/photos/status", timeout=90000).json().get("pictures", {})
            except Exception as e:
                st = {}
                print(f"note: status read failed ({e})", flush=True)
            r, W, th = one_load(s, s.base, None)
            if r is None:
                print(f"INVALID {browser} cold {i}: no preview was drawn", flush=True)
                sys.exit(3)
            r.update(jump_and_looks(s, browser, []))
            r.update(browser=browser, mode="cold", run=i, utc=time.strftime("%H:%M:%S", time.gmtime()), library_ready=st.get("ready"))
            if i == 0:
                s.shot(f"c312next-{browser}-cold-lookalikes")
            print("M " + json.dumps(r), flush=True)
            rows.append(r)
        finally:
            s.__exit__(None, None, None)
    # warm: one browser, first load fills the cache, then `runs` timed loads
    s = new_session()
    try:
        one_load(s, s.base, None)
        for i in range(runs):
            r, W, th = one_load(s, s.base, None)
            if r is None:
                print(f"INVALID {browser} warm {i}: no preview was drawn", flush=True)
                sys.exit(3)
            r.update(browser=browser, mode="warm", run=i, utc=time.strftime("%H:%M:%S", time.gmtime()))
            print("M " + json.dumps(r), flush=True)
            rows.append(r)
    finally:
        s.__exit__(None, None, None)
    return rows


def arg(name, default=None):
    """kit jobs get no env: options come as arguments (--runs N --browser firefox|chromium --selftest)"""
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else default


def main():
    if "--maths" in sys.argv:
        maths()
    runs = int(arg("--runs", "5"))
    selftest = "--selftest" in sys.argv
    browsers = [arg("--browser")] if arg("--browser") else ["firefox", "chromium"]
    allrows = []
    for b in browsers:
        allrows += run(b, runs, selftest)
    if selftest:
        return
    if not allrows:
        print("FAIL: 0 loads measured")
        sys.exit(1)
    keys = ["wasm_dl_ms", "wasm_compile_ms", "wasm_ready_ms", "months_reply_ms", "scrubber_ms", "first_tile_ms", "tile12_ms",
            "first_tile_from_hook_ms", "tile12_from_hook_ms", "jump_first_ms", "jump_12_ms", "look_first_ms", "look_reply_ms"]
    for b in browsers:
        for mode in ("cold", "warm"):
            rs = [r for r in allrows if r["browser"] == b and r["mode"] == mode]
            summ = {k: stats([r[k] for r in rs if r.get(k) is not None]) for k in keys}
            print(f"SUMMARY {b} {mode} runs={len(rs)} " + json.dumps(summ), flush=True)


if __name__ == "__main__":
    main()
