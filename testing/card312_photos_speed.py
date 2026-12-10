#!/usr/bin/env python3
# Last updated: 2026-12-10
"""Card 312: Photos preview timing WITHOUT a poll loop (replaces the S0 script, whose 16 ms starsheets.wait() poll added ~400 ms).
Run on CT105 through the kit (test server must hold a seeded Photos folder, see starbase-seed-photos.py):
  starbase-browser-kit run photos-speed testing/card312_photos_speed.py --folder ada/Photos12k/Big500|"" (empty = whole library) [--runs 5] [--label main]
  python3 testing/card312_photos_speed.py --selftest      (no browser: checks the median/p90 maths)
How it measures: an init script in the page (before the app starts) wraps the WebGL texture uploads and notes performance.now()
at the next animation frame after each preview-sized upload (64..512 px both ways: a drawn preview; the font atlas is another size),
and a PerformanceObserver notes when each /api/photos/thumb reply finished. Nothing in the page is asked while loading; the script
reads the marks ONCE per phase after a fixed wait. Zero point t0 = performance.now() taken in the same call that opens Photos.
Per run (cold: fresh browser context each time), three numbers:
  first_screen_ms  = first preview drawn
  all_visible_ms   = the k-th preview drawn, k = number of previews on screen once settled (test hook textures.onscreen)
  scroll_loaded_ms = from the first wheel step to the last preview drawn after it (the new rows fully drawn)
Output: one 'M {json}' line per run, then 'SUMMARY' with median and p90 over the runs. A run with zero marks is INVALID (exit 3)."""
import argparse, json, os, sys, time, statistics

INIT_JS = r"""
(() => {
  const W = window.__sb312 = {up: [], drawn: [], thumbs: []};
  const wrap = (proto) => {
    if (!proto) return;
    for (const [name, wi, hi] of [["texImage2D", 3, 4], ["texSubImage2D", 4, 5]]) {
      const orig = proto[name];
      if (!orig) continue;
      proto[name] = function (...a) {
        const r = orig.apply(this, a);
        const w = a[wi], h = a[hi];
        if (typeof w === "number" && typeof h === "number" && w >= 64 && w <= 512 && h >= 64 && h <= 512) {
          W.up.push(performance.now());
          requestAnimationFrame(() => W.drawn.push(performance.now()));
        }
        return r;
      };
    }
  };
  wrap(window.WebGLRenderingContext && WebGLRenderingContext.prototype);
  wrap(window.WebGL2RenderingContext && WebGL2RenderingContext.prototype);
  try {
    new PerformanceObserver((l) => { for (const e of l.getEntries()) if (e.name.includes("/api/photos/thumb/")) W.thumbs.push(e.responseEnd); })
      .observe({type: "resource", buffered: true});
  } catch (e) {}
})();
"""

def pct(v, p):
    v = sorted(v)
    import math
    return v[max(0, min(len(v) - 1, math.ceil(p / 100 * len(v)) - 1))] if v else None

def summary(vals):
    return {"median": statistics.median(vals), "p90": pct(vals, 90), "n": len(vals)} if vals else {"median": None, "p90": None, "n": 0}

def derive(drawn, t0, k, t_scroll):
    """drawn = performance.now() marks, t0 = zero point, k = previews on screen when settled, t_scroll = first wheel step.
    Returns (first_screen, all_visible, scroll_loaded) in ms, or None where the marks do not cover it."""
    before = sorted(d - t0 for d in drawn if d < t_scroll)
    after = sorted(d for d in drawn if d >= t_scroll)
    first = before[0] if before else None
    allv = before[min(k, len(before)) - 1] if before and k else None
    sl = after[-1] - t_scroll if after else None
    return first, allv, sl

def selftest():
    bad = 0
    def eq(name, got, want):
        nonlocal bad
        ok = got == want; print(("PASS " if ok else "FAIL ") + f"{name}: {got} (want {want})"); bad += (not ok)
    eq("median of 5", summary([5, 1, 3, 2, 4])["median"], 3)
    eq("p90 of 10", summary(list(range(1, 11)))["p90"], 9)
    eq("p90 of 5", summary([10, 20, 30, 40, 50])["p90"], 50)
    # marks: zero point 1000, previews drawn at 1300/1350/1400, scroll at 2000, new previews at 2100 and 2250
    eq("derive", derive([1300, 1350, 1400, 2100, 2250], 1000, 3, 2000), (300, 400, 250))
    eq("k larger than marks", derive([1300], 1000, 5, 2000), (300, 300, None))
    eq("no marks", derive([], 1000, 3, 2000), (None, None, None))
    print(f"PHOTOS-TIMING SELFTEST {'PASS' if not bad else 'FAIL'}"); sys.exit(1 if bad else 0)

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--folder", default="ada/Photos12k/Big500"); ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--label", default="run"); ap.add_argument("--settle", type=float, default=4.0, help="seconds to wait before reading marks (a wait, not a poll)")
    ap.add_argument("--mode", choices=["cold", "warm"], default="cold", help="warm = same context, second load (browser cache primed)")
    ap.add_argument("--k", type=int, default=12, help="all_visible = time until the k-th preview is drawn (S0 used 12)")
    ap.add_argument("--selftest", action="store_true"); a = ap.parse_args()
    if a.selftest: selftest()
    sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
    from starbase_browser import _login, _store_js, session
    res = {"first_screen_ms": [], "all_visible_ms": [], "scroll_loaded_ms": []}
    with session(verify_theme=False) as s:
        n = -1; bad_tries = 0
        while n + 1 < a.runs:
            n += 1
            ctx = s.browser.new_context(color_scheme="dark", viewport={"width": 1280, "height": 900}, device_scale_factor=1)
            ctx.add_init_script(_store_js(True)); ctx.add_init_script(INIT_JS); _login(ctx, s.base, "ada", "adapassword")
            if a.mode == "warm":  # prime the browser cache (wasm, previews) with one load, then measure a fresh page of the SAME context
                pp = ctx.new_page(); pp.goto(s.base + "/?test"); pp.wait_for_function("window.starsheets", timeout=60000)
                pp.evaluate("starsheets.run('home:photos',{on:true})"); pp.wait_for_timeout(int(a.settle * 1000)); pp.close()
            page = ctx.new_page(); page.goto(s.base + "/?test")
            page.wait_for_function("window.starsheets", timeout=60000)
            hook = lambda e: json.loads(page.evaluate(f"starsheets.wait({e})")).get("ok") or {}
            # one call: take t0, then open Photos on the seeded folder
            t0 = page.evaluate("(() => { const t = performance.now(); starsheets.run('home:photos',{on:true}); "
                               + (f"starsheets.run('home:photos:folder',{{path:{json.dumps(a.folder)}}}); " if a.folder else "") + "return t; })()")
            page.wait_for_timeout(int(a.settle * 1000))
            k_hook = ((hook("starsheets.state()").get("home") or {}).get("photos", {}).get("textures", {}) or {}).get("onscreen", 0)
            k = a.k  # fixed count so every run measures the same thing (the hook's onscreen varied 9..14 between identical runs)
            page.mouse.move(640, 450)
            t_scroll = page.evaluate("performance.now()")
            for _ in range(10): page.mouse.wheel(0, 600); page.wait_for_timeout(100)
            page.wait_for_timeout(int(a.settle * 1000))
            drawn = page.evaluate("window.__sb312.drawn"); thumbs = page.evaluate("window.__sb312.thumbs")
            first, allv, sl = derive(drawn, t0, k, t_scroll)
            if first is None or sl is None or not k:
                bad_tries += 1; print(f"RETRY: no usable marks (drawn={len(drawn)} thumbs={len(thumbs)} k_hook={k_hook}); try {bad_tries}", flush=True); ctx.close()
                if bad_tries > 3: print("INVALID: marks missing 4 times; folder seeded? upload size filter?"); sys.exit(3)
                n -= 1; continue
            for key, v in zip(res, (first, allv, sl)): res[key].append(round(v))
            print("M " + json.dumps({"label": a.label, "mode": a.mode, "run": n, "first_screen_ms": round(first), "all_visible_ms": round(allv), "scroll_loaded_ms": round(sl),
                                     "onscreen_hook": k_hook, "uploads": len(drawn), "thumb_replies": len(thumbs), "browser": s.browser.browser_type.name, "version": s.browser.version}), flush=True)
            ctx.close()
    print("SUMMARY " + json.dumps({"label": a.label, "mode": a.mode, "browser": s.browser.browser_type.name, "folder": a.folder, **{k: summary(v) for k, v in res.items()}}), flush=True)

if __name__ == "__main__":
    main()
