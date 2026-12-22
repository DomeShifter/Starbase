#!/usr/bin/env python3
"""Card 430: values typed in Sheets with a real keyboard, Enter or Tab after each, land in the cells they were typed for,
also when several keys arrive within one drawn frame.
  (default)   the proof: 60 values per case, on a page that draws every 150 ms and at the page's own pace
  measure     how often it goes wrong: 200 values per case at normal typing speed (8 keys a second, about 95 words a
              minute) and at 20, 50, 80 and 120 keys a second, on a page at its own pace and on one that draws slowly.
              Prints counts; wrong cells are not a FAIL here.
  normal      1000 values at 8 keys a second on the page at its own pace, then 200 each with frames at least 33, 50, 100
              and 200 ms apart: wrong cells per 1000 values at which frame time. Only means something on a quiet machine.
Each result names the time between the browser's frames while typing (median and the slowest 5%) and the machine's load.
The keys come from the X server (xdotool), as from a real keyboard: Playwright's own keys wait for Chromium to answer
each one, so several never share a frame there and the fault stayed unseen.
A slow page is made by handing out animation frames only every N ms. The keys themselves are still taken when they are
pressed, as with a page that draws a big sheet slowly, so several wait for the same frame.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card430-key-order-input.py [measure]
Exit 1 on any FAIL, 3 when the test itself is broken (keys never shared a frame, a control not noticed)."""
import json, os, secrets, subprocess, sys, time
from urllib.parse import quote
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
MEASURE, NORMAL = "measure" in sys.argv[1:], "normal" in sys.argv[1:]
FAILS = []
# Frames no closer together than window.__gap ms; counts key presses per drawn frame.
FRAMES = r"""(() => { const raf = window.requestAnimationFrame.bind(window); window.__gap = 0; window.__keys = 0; window.__total = 0; window.__shared = 0; window.__most = 0; let last = 0;
 window.requestAnimationFrame = f => { const go = () => raf(t => { last = performance.now(); if (window.__keys > 1) window.__shared++; window.__most = Math.max(window.__most, window.__keys); window.__keys = 0; f(t); });
   const left = window.__gap - (performance.now() - last); if (left > 1) return setTimeout(go, left); return go(); };
 window.__times = []; let seen = 0; const probe = t => { if (seen && window.__probe) window.__times.push(t - seen); seen = t; raf(probe); }; raf(probe);
 window.addEventListener('keydown', () => { window.__keys++; window.__total++; }, true); })();"""


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what + " | " + str(d)[:500], flush=True)
    if not ok: FAILS.append(what)


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        c, p = s.ctx, s.page
        p.add_init_script(FRAMES)

        def state(): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}

        def run(name, **params):
            r = json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))
            if "err" in r: invalid(f"command {name}: {r}")

        def new_sheet():
            r = c.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c430'))}&folder=&token=r{secrets.token_hex(5)}")
            fid = r.json()["id"]; s.goto(f"/?file={fid}&test", page=p); end = time.time() + 90
            while time.time() < end:
                try:
                    if state().get("fileId") == fid: break
                except Exception: pass
                time.sleep(0.3)
            else: invalid("the sheet did not open")
            p.mouse.click(600, 500); time.sleep(0.5)

        def cells(rng):
            run("selection.set", range=rng); st = state()
            return {a: t for a, t in (st.get("cells") or st.get("selection_cells") or []) if t}

        def case(key, rate, gap, count):
            """Types `count` values, `rate` keys a second, and compares every cell."""
            new_sheet(); run("selection.set", range="A1")
            p.evaluate(f"() => {{ window.__gap = {gap}; window.__shared = 0; window.__most = 0; window.__total = 0; window.__times = []; window.__probe = true; }}")
            want, keys, took = {}, [], 0

            def send():
                nonlocal took
                t0 = time.perf_counter()
                subprocess.run(["xdotool", "key", "--delay", str(round(1000 / rate)), *keys], check=True)
                took += time.perf_counter() - t0; keys.clear()

            def settled():
                """Waits until the page has had no new key for 3 s (a slow page has keys waiting)."""
                seen, since, end = None, time.time(), time.time() + 60
                while time.time() < end:
                    time.sleep(0.5); now = p.evaluate("window.__total")
                    if now != seen: seen, since = now, time.time()
                    elif time.time() - since > 3: break
            for n in range(count):
                text = f"{chr(97 + n % 26) * 2}{n:02d}"
                want[f"A{n + 1}" if key == "Enter" else f"{chr(65 + n % 20)}{n // 20 + 1}"] = text
                keys += [*text, "Return" if key == "Enter" else "Tab"]
                if key == "Tab" and n % 20 == 19:  # the next row
                    send(); settled(); run("selection.set", range=f"A{n // 20 + 2}")
            if keys: send()
            settled(); shared, most, total = p.evaluate("[window.__shared, window.__most, window.__total]"); p.evaluate("window.__gap = 0")
            sent = sum(len(t) + 1 for t in want.values())
            if total != sent: invalid(f"{sent} keys sent, the page saw {total}")
            frames = p.evaluate("(() => { window.__probe = false; return window.__times.sort((a, b) => a - b); })()")
            if len(frames) < 10: invalid(f"only {len(frames)} frame times")
            mid, slow = (max(gap, round(frames[int(len(frames) * q)])) for q in (0.5, 0.95))
            got = {}
            for row in range(1, count + 6, 100): got.update(cells(f"A{row}:T{row + 99}"))
            wrong = sorted(k for k in set(want) | set(got) if want.get(k) != got.get(k))
            print(f"CASE {b} {key} asked={rate}/s real={sent / took:.0f}/s frame>={gap}ms frame time={mid}ms (slowest 5%: {slow}ms) load5={open('/proc/loadavg').read().split()[1]} "
                  f"values={count} wrong={len(wrong)} per 1000={1000 * len(wrong) / count:.0f} "
                  f"frames with several keys={shared} most keys in a frame={most} e.g. {[(k, want.get(k), got.get(k)) for k in wrong[:3]]}", flush=True)
            return wrong, shared, want

        if NORMAL:
            for gap, count in ((0, 1000), (33, 200), (50, 200), (100, 200), (200, 200)): case("Enter", 8, gap, count)
            return
        if MEASURE:
            for key, rate, gap in (("Enter", 8, 0), ("Enter", 20, 0), ("Enter", 50, 0), ("Enter", 80, 0), ("Enter", 120, 0),
                                   ("Enter", 8, 100), ("Enter", 20, 100), ("Enter", 8, 250), ("Enter", 20, 250),
                                   ("Tab", 8, 0), ("Tab", 20, 0), ("Tab", 50, 0), ("Tab", 120, 0), ("Tab", 8, 100)): case(key, rate, gap, 200)
            return
        for key in ("Enter", "Tab"):
            wrong, shared, want = case(key, 40, 150, 60)
            if shared < 20: invalid(f"only {shared} frames had several keys: nothing proven")
            check(not wrong, f"{b}: {key}, many keys in one frame: all 60 values are in their own cells", wrong[:8])
            p.screenshot(path=os.path.join(s.shots, f"{b}-{key}.png"))
            wrong, _, want = case(key, 40, 0, 60)
            check(not wrong, f"{b}: {key}, the page's own pace: all 60 values are in their own cells", wrong[:8])
        # The comparison sees a wrong cell.
        run("cell.set", cell="A1", input="planted")
        if cells("A1:T5").get("A1") == want["A1"]: invalid("a wrong value was not noticed")


main()
print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
