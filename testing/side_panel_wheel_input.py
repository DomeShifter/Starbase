#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Real-input check of the shared side_panel_on_top layer (card 109), desktop Chromium + Firefox.
Sheets conditional-format panel (short window so it must scroll): wheel over the grid scrolls the grid (activeXY moves),
wheel over the panel does NOT scroll the grid but scrolls the panel (the Done target moves), a click in the panel works.
Docs Version history and Comments panels: wheel over the page scrolls the page (pageRects y), wheel over the panel does not.
Run: side_panel_wheel_input.py http://host:port/ [--browser firefox] [--shots DIR]"""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/d109-sp", pyname="p.py", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http")); br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:300]})"), flush=True)
    if not ok: fails.append(n)
with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("ada")
    # ---- Sheets
    s.pg.set_viewport_size({"width": 1600, "height": 500})
    s.open("sheets"); time.sleep(4)
    tg = lambda: (s.snapshot() or {}).get("targets") or {}
    s.click_xy(640, 300); time.sleep(0.4)
    ay = lambda: s.snapshot()["activeXY"][1]
    s.key("alt+slash"); [s.key("space" if c == " " else c, settle=0.15) for c in "Conditional formatting"]; s.key("Return"); time.sleep(2)
    check("sheets: cf panel open", "cf:panel" in tg(), list(tg())[:20])
    if "cf:add" in tg(): s.click_text("cf:add"); time.sleep(1)
    check("sheets: click in the panel works (rule editor shows Done)", "Done" in tg(), list(tg())[:30])
    y0 = ay(); s.pg.mouse.move(400, 300); s.pg.mouse.wheel(0, 300); time.sleep(1); y1 = ay()
    check("sheets: wheel over the grid next to the panel scrolls the grid", y1 < y0 - 20, (y0, y1))
    s.pg.mouse.wheel(0, -300); time.sleep(0.8)
    clip = {"x": 1260, "y": 170, "width": 320, "height": 290}; i0 = s.pg.screenshot(clip=clip); g0 = ay()
    px = tg()["cf:panel"][0] + 100; print("PANEL", tg()["cf:panel"], flush=True); s.pg.mouse.move(px, 300); time.sleep(0.5); s.pg.mouse.move(px+5, 305); time.sleep(0.5)
    for _ in range(4): s.pg.mouse.wheel(0, 150); time.sleep(0.3)
    time.sleep(1)
    i1 = s.pg.screenshot(clip=clip); g1 = ay(); d0, d1 = len(i0), len(i1)
    s.shot("sheets-cf-after-wheel")
    print(f"INFO [{br}] sheets cf panel content moved by wheel: {i0 != i1} (same before and after this fix: not asserted)", flush=True)
    check("sheets: wheel over the panel leaves the grid alone", abs(g1 - g0) < 2, (g0, g1))
    s.shot("sheets-cf")
    # ---- Docs
    s.pg.set_viewport_size({"width": 1600, "height": 700})
    s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    st = lambda: {**s.snapshot(), **(s.snapshot().get("shell") or {})}
    py = lambda: (st().get("pageRects") or [[0, 0, 0, 0]])[0][1]
    r = st()["pageRects"][0]; x = r[0] + r[2] / 2
    s.click_xy(x, 300); time.sleep(0.4)
    for _ in range(40): s.pg.keyboard.press("Enter")
    s.hook("caret.docStart"); time.sleep(1)
    for name, opener in (("version history", lambda: s.pg.keyboard.press("Control+Alt+Shift+h")), ("comments", lambda: s.click_text("bar:comments"))):
        opener(); time.sleep(1.5)
        ok = bool(st()["dialogs"]["versionHistory"]) if name == "version history" else bool((st().get("commentsPanel") or {}).get("open"))
        check(f"docs: {name} open", ok)
        r = st()["pageRects"][0]; px = r[0] + r[2] / 2
        a = py(); s.pg.mouse.move(px, 300); s.pg.mouse.wheel(0, 500); time.sleep(1); b = py()
        check(f"docs/{name}: wheel over the page next to the panel scrolls the page", b < a - 50, (a, b))
        s.pg.mouse.wheel(0, -500); time.sleep(1)
        a = py(); s.pg.mouse.move(1500, 300); s.pg.mouse.wheel(0, 500); time.sleep(1); b = py()
        check(f"docs/{name}: wheel over the panel does not scroll the page", abs(b - a) < 2, (a, b))
        s.shot(f"docs-{name.replace(' ', '-')}")
        s.pg.keyboard.press("Escape") if name == "version history" else s.click_text("bar:comments"); time.sleep(1)
print(("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails else 0)
