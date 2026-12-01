#!/usr/bin/env python3
"""Card 129 step D, real input. Docs: no 1 2 Auto box; Editing is a framed dropdown that opens
Editing / Suggesting / Viewing and really switches mode; View > Pages still works; smoke (click, type, wheel).
Slides: smoke (click a slide, type, add slides, wheel the strip). Shots at 1280/960/640 (light) + 1280 dark
for the mockup gate (LOOK: blue selected-slide outline, 14 px notes, Editing button).
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Needs starbase_ui.py (~/.claude/tools)."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c129d-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(name)


def tgts(s):
    return (s.snapshot() or {}).get("targets") or {}


def wait_target(s, name, secs=6):
    end = time.time() + secs
    while time.time() < end:
        if name in tgts(s):
            return True
        time.sleep(0.3)
    return False


def docs(s, theme):
    s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    st = lambda: {**s.snapshot(), **(s.snapshot().get("shell") or {})}  # noqa: E731
    for w in ((1280, 960, 640) if theme == "light" else (1280,)):
        s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
        t = tgts(s)
        check(f"docs {w}: no 1 2 Auto box", bool(t) and not any(k.startswith("pages ") for k in t), list(t))
        check(f"docs {w}: Editing dropdown shown", "mode:dropdown" in t, list(t))
        s.shot(f"{br}-docs-{theme}-{w}")
    if theme != "light":
        return
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
    check("docs: starts in editing", st().get("mode") == "editing", st().get("mode"))
    s.click_text("mode:dropdown")
    ok = wait_target(s, "mode:Suggesting")
    check("docs: Editing menu opens with Editing/Suggesting/Viewing rows",
          ok and all(f"mode:{m}" in tgts(s) for m in ("Editing", "Suggesting", "Viewing")), list(tgts(s)))
    s.shot(f"{br}-docs-editing-menu")
    if ok:
        s.click_text("mode:Suggesting"); time.sleep(1)
        check("docs: picking Suggesting switches mode", st().get("mode") == "suggesting", st().get("mode"))
        s.click_text("mode:dropdown")
        if wait_target(s, "mode:Editing"):
            s.click_text("mode:Editing"); time.sleep(1)
        check("docs: back to Editing", st().get("mode") == "editing", st().get("mode"))
    s.hook("stardocs.pages2"); time.sleep(1)
    check("docs: View > Pages still switches", st().get("pagesSideBySide") == "pages2", st().get("pagesSideBySide"))
    s.hook("stardocs.pages1"); time.sleep(1)
    # Smoke: click into the page, type, wheel.
    r = (st().get("pageRects") or [None])[0]
    check("docs: page rect in snapshot", bool(r), st().get("pageRects"))
    if not r:
        return
    x, y = r[0] + r[2] / 2, max(r[1] + 80, 260)
    s.click_xy(x, y); time.sleep(0.4)
    s.pg.keyboard.type("Card one two nine", delay=20); time.sleep(1)
    check("docs smoke: typed text is in the document", "Card one two nine" in (st().get("text") or ""), (st().get("text") or "")[-120:])
    for _ in range(40): s.pg.keyboard.press("Enter")
    s.hook("caret.docStart"); time.sleep(1)
    y0 = st()["pageRects"][0][1]
    s.pg.mouse.move(x, y); s.pg.mouse.wheel(0, 600); time.sleep(1.2)
    y1 = st()["pageRects"][0][1]
    check("docs smoke: wheel scrolls the page", y1 < y0 - 50, (y0, y1))


def slides(s, theme):
    s.open("slides", path="/slides/?new=1&test"); time.sleep(4)
    for _ in range(2): s.hook("slide.new")
    time.sleep(1)
    n0 = s.snapshot("slides") or 0
    check(f"slides {theme}: deck has 3 slides", n0 >= 3, n0)
    for w in ((1280, 960, 640) if theme == "light" else (1280,)):
        s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
        check(f"slides {w}: toolbar shown", "chrome:toolbar" in tgts(s), list(tgts(s)))
        s.shot(f"{br}-slides-{theme}-{w}")  # LOOK: blue selected outline, 14 px notes
    if theme != "light":
        return
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
    tb = tgts(s).get("chrome:toolbar")
    check("slides: toolbar rect", bool(tb), tb)
    if not tb:
        return
    cx, cy = tb[0], tb[1]  # targets are rect centres
    # Smoke: click the slide title (left of the toolbar centre, below the toolbar), type.
    s.click_xy(cx - 120, cy + 140); time.sleep(1)
    s.pg.keyboard.type("Hello", delay=40); time.sleep(1)
    d = s.snapshot("documents") or [{}]
    check("slides smoke: typing into the slide marks the deck changed", bool(d[0].get("dirty")) and "Hello" in (s.snapshot("shapeDump") or ""), (d, (s.snapshot("shapeDump") or "")[:200]))
    s.key("Escape")
    for _ in range(8): s.hook("slide.new")
    time.sleep(1)
    check("slides: slides added", (s.snapshot("slides") or 0) >= 10, s.snapshot("slides"))
    clip = {"x": 0, "y": cy + 25, "width": 170, "height": 500}
    before = s.pg.screenshot(clip=clip)
    s.pg.mouse.move(80, cy + 250); s.pg.mouse.wheel(0, 800); time.sleep(1.2)
    check("slides smoke: wheel scrolls the slide strip", s.pg.screenshot(clip=clip) != before)


for theme in ("light", "dark"):
    with U.Session(br, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        docs(s, theme)
        slides(s, theme)
print("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}", flush=True)
sys.exit(1 if fails else 0)
