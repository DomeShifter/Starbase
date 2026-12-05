#!/usr/bin/env python3
# Last updated: 2026-12-05T06:01:53Z
"""Card 256: no white flash between the loading splash and the app in dark mode (keep this script: rerun it for
any change to the splash, the start-up code or the page colours).

Run:  TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run <job> testing/card256_dark_flash.py
      (optional args: --runs 5  --only drive,photos,docs,signin,reload,light)

Records every frame from navigation until 2 s after the app's test hook exists (Chromium: the DevTools screencast,
every painted frame; Firefox: back-to-back screenshots, ~15-30 per second) and measures each frame's mean
brightness (0-255) inside the browser, so no image library is needed. The page starts from a dark data: page, so any
bright frame comes from Starbase. Dark cases FAIL on any frame brighter than 128 and 40 over the
finished frame (the splash is #0F1117 ~ 17; Docs' white paper ~140); light cases FAIL on any frame darker than 128 and 40 under it (light must stay light). Prints load times (navigation -> test hook, and
-> splash gone) so before/after runs can be compared."""
import os, statistics, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

LUM_JS = """async (b64) => { const img = new Image(); img.src = 'data:image/jpeg;base64,' + b64; await img.decode();
  const c = document.createElement('canvas'); c.width = 64; c.height = 40; const x = c.getContext('2d');
  x.drawImage(img, 0, 0, 64, 40); const d = x.getImageData(0, 0, 64, 40).data; let s = 0;
  for (let i = 0; i < d.length; i += 4) s += 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2];
  return s / (d.length / 4); }"""
READY_JS = "!!(window.starsheets || window.stardocs || window.starslides)"
SPLASH_JS = "!document.querySelector('[id$=\"_loading\"]')"
START = "data:text/html,<body style='background:%23{}'></body>"  # dark: the splash colour; light: the light page


def capture(s, url, dark, reload=False, after=2.0, limit=120):
    """Frames [(seconds since navigation, base64 jpeg)] + (t_hook, t_splash_gone), all from a fresh tab."""
    pg = s.ctx.new_page(); pg.goto(START.format('0F1117' if dark else 'F0F4F9'))
    if reload:  # the page is loaded once, then reloaded (F5) while recording
        pg.goto(url, wait_until="commit"); pg.wait_for_function(READY_JS, timeout=limit * 1000); time.sleep(1.5)
    frames, acks, t_hook, t_splash = [], [], None, None
    cdp = None
    if s.br == "chromium":
        cdp = s.ctx.new_cdp_session(pg)
        cdp.on("Page.screencastFrame", lambda f: (frames.append((time.time() - t0, f["data"])), acks.append(f["sessionId"])))
        cdp.send("Page.startScreencast", {"format": "jpeg", "quality": 40, "maxWidth": 320, "maxHeight": 200, "everyNthFrame": 1})
        time.sleep(0.3); frames.clear()
    t0 = time.time()
    if reload: pg.reload(wait_until="commit")
    else: pg.goto(url, wait_until="commit")
    end = time.time() + limit
    while time.time() < end:
        if cdp:
            while acks:
                try: cdp.send("Page.screencastFrameAck", {"sessionId": acks.pop(0)})
                except Exception: pass
            pg.wait_for_timeout(8)
        else:
            try: frames.append((time.time() - t0, __import__("base64").b64encode(pg.screenshot(type="jpeg", quality=30, scale="css", timeout=5000)).decode()))
            except Exception: pass
        try:
            if t_hook is None and pg.evaluate(READY_JS): t_hook = time.time() - t0; end = min(end, time.time() + after)
            if t_splash is None and pg.evaluate(SPLASH_JS): t_splash = time.time() - t0
        except Exception: pass  # mid-navigation
    if cdp:
        try: cdp.send("Page.stopScreencast")
        except Exception: pass
    pg.close()
    return frames, t_hook, t_splash


def measure(s, frames):
    pg = s.ctx.new_page(); pg.goto(START.format('0F1117'))
    out = [(t, pg.evaluate(LUM_JS, b)) for t, b in frames]
    pg.close()
    return out


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    runs = int(a[a.index("--runs") + 1]) if "--runs" in a else 1
    only = a[a.index("--only") + 1].split(",") if "--only" in a else ["drive", "photos", "docs", "signin", "reload", "light"]
    testn = int(os.environ.get("SBK_TESTN") or os.environ.get("TESTN") or 30)
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with ui.Session(testn=testn, outdir=os.environ.get("SBK_SHOTS_DIR", "shots")) as s:
        b = s.base
        cases = [("drive", True, "/?app=drive&test", True, False), ("photos", True, "/?app=photos&test", True, False),
                 ("docs", True, "/docs/?new=1&test", True, False), ("signin", True, "/?test", False, False),
                 ("reload", True, "/?test", True, True), ("light", False, "/?app=drive&test", True, False),
                 ("light", False, "/docs/?new=1&test", True, False)]
        signed = False
        for name, dark, path, sign, reload in cases:
            if name not in only: continue
            ui.set_theme(s.ctx, dark)  # init scripts stack: the last one added wins
            if sign and not signed: s.sign_in("ada"); signed = True
            if not sign and signed: s.ctx.clear_cookies(); signed = False
            hooks, splashes = [], []
            for r in range(runs):
                frames, th, ts = capture(s, b + path, dark, reload=reload)
                lum = measure(s, frames)
                hooks.append(th or -1); splashes.append(ts or -1)
                # The finished app sets the bar: Docs in dark still shows its white paper (lum ~140), so a dark
                # frame is "bright" when over 128 AND well over the finished frame; light mirrors that.
                last = lum[-1][1] if lum else 0
                isbad = (lambda l: l > max(128, last + 40)) if dark else (lambda l: l < min(128, last - 40))
                print("LUMS", name, path, [(round(t, 2), round(l)) for t, l in lum], flush=True)
                bad = [(round(t, 3), round(l)) for t, l in lum if isbad(l)]
                # A frame's index and time, so a before/after can name the exact frame.
                first = next(((i, t, l) for i, (t, l) in enumerate(lum) if isbad(l)), None)
                rec(f"{name}{'' if dark else ' (light)'} {path} run{r + 1}: {len(lum)} frames, {len(bad)} {'bright' if dark else 'dark'}",
                    not bad and len(lum) > 3 and th is not None,
                    f"first bad frame #{first[0]} at {first[1]:.3f}s lum {first[2]:.0f}" if first else
                    f"lum min {min((l for _, l in lum), default=0):.0f} max {max((l for _, l in lum), default=0):.0f}")
            print(f"TIMES {name} {path}: hook median {statistics.median(hooks):.2f}s {[round(h, 2) for h in hooks]}, "
                  f"splash gone median {statistics.median(splashes):.2f}s", flush=True)
        if signed:
            pg = s.ctx.new_page(); pg.goto(b + "/?test", wait_until="commit"); pg.wait_for_function(READY_JS, timeout=120000); time.sleep(3)
            pg.screenshot(path=os.path.join(s.outdir, "card256-drive-after-load.png")); pg.close()
    print("ALL PASS" if res and all(res) else "SOME FAIL", flush=True)
    return 0 if res and all(res) else 1


if __name__ == "__main__":
    sys.exit(main())
