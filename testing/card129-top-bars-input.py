#!/usr/bin/env python3
"""Card 129 part 2, real input. Slides: Slideshow is left of Share (not beige), Share still next to the picture, the shared font size box takes a typed size; Slides and Docs: shots at 1280/960/640 for the mockup gate (LOOK: outlined Slideshow, one ... button, size box). Smoke (click, type, wheel) as step D.

Older docstring: Card 129 step D. Docs: no 1 2 Auto box; Editing is a framed dropdown that opens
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
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c129e-in", pyname="p.py", shots_to=shots))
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



def top_bars(s, theme):
    s.open("slides"); time.sleep(4)
    for _ in range(2): s.hook("slide.new")
    time.sleep(1)
    for w in ((1280, 960, 640) if theme == "light" else (1280,)):
        s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
        t = tgts(s)
        ss, sh = t.get("Slideshow"), t.get("Share")
        check(f"slides {w} {theme}: Slideshow is just left of Share", bool(ss and sh) and ss[0] < sh[0] and sh[0] - ss[0] < 150, (ss, sh))
        if w >= 960:  # at 640 the size box lives in the "..." menu by design
            check(f"slides {w} {theme}: size box in the toolbar", "toolbar:size" in t, list(t))
        s.shot(f"{br}-slides-top-{theme}-{w}")
    if theme != "light":
        return
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
    t = tgts(s)
    if "toolbar:size" in t:
        x, y = t["toolbar:size"]
        s.click_xy(x, y); time.sleep(0.6)
        s.pg.keyboard.type("32", delay=40); s.key("Enter"); time.sleep(1)
        check("slides: typing 32 + Enter in the size box does not break the page", "chrome:toolbar" in tgts(s))
        s.shot(f"{br}-slides-size-typed")
    # Smoke: click a slide's title, type, wheel the strip.
    tb = tgts(s).get("chrome:toolbar")
    check("slides: toolbar rect", bool(tb), tb)
    if not tb:
        return
    cx, cy = tb[0], tb[1]
    s.hook("insert.textBox"); time.sleep(1)  # a blank deck has no text to click: add a text box (enters editing)
    s.pg.keyboard.type("Hello", delay=40); time.sleep(1)
    check("slides smoke: typed text reached the slide", "Hello" in (s.snapshot("shapeDump") or ""), (s.snapshot("shapeDump") or "")[:200])
    s.key("Escape")
    for _ in range(8): s.hook("slide.new")
    time.sleep(1)
    clip = {"x": 0, "y": cy + 25, "width": 170, "height": 500}
    before = s.pg.screenshot(clip=clip)
    s.pg.mouse.move(80, cy + 250); s.pg.mouse.wheel(0, 800); time.sleep(1.2)
    check("slides smoke: wheel scrolls the slide strip", s.pg.screenshot(clip=clip) != before)


def docs_bar(s, theme):
    s.open("docs"); time.sleep(3)
    for w in ((1280, 960, 640) if theme == "light" else (1280,)):
        s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
        t = tgts(s)
        check(f"docs {w} {theme}: toolbar shown", bool(t), list(t))
        s.shot(f"{br}-docs-top-{theme}-{w}")


for theme in ("light", "dark"):
    with U.Session(br, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        top_bars(s, theme)
        docs_bar(s, theme)
print("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}", flush=True)
sys.exit(1 if fails else 0)
