#!/usr/bin/env python3
"""Docs take real clicks, typing and the mouse wheel (card #109: "it is not possible to scroll or
type anything"). Real input only: a click into the page, three typed lines, wheel down then up.
Checked with the comments side panel shut, then open (it pushes the page aside on a wide window).
Args: BASE_URL --browser chromium|firefox [--shots DIR]
Uses starbase_ui and the StarDocs test hook: text, shell.pageRects (page rectangles on screen:
their y moves when the page scrolls), shell.commentsPanel {open}. House target: bar:comments.
Not run when written: the verify helper runs it in Chromium and Firefox."""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/d109-in", pyname="p.py", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http")); br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
tag = br; fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{tag}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("ada"); s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    def st():
        x = s.snapshot(); return {**x, **(x.get("shell") or {})}
    def page_y():
        r = (st().get("pageRects") or [[0, 0, 0, 0]])[0]; return r[1]
    def page_mid():
        r = (st().get("pageRects") or [[0, 0, 0, 0]])[0]; return r[0] + r[2] / 2, 300
    for phase, want_open in (("shut", False), ("open", True)):
        tag = f"{br}/{phase}"
        if want_open:
            s.click_text("bar:comments"); time.sleep(1.2)
        check("comments panel state", bool((st().get("commentsPanel") or {}).get("open")) == want_open, st().get("commentsPanel"))
        x, y = page_mid()
        s.click_xy(x, y); time.sleep(0.5)
        lines = [f"Line one {phase}", f"Line two {phase}", f"Line three {phase}"]
        for i, line in enumerate(lines):
            s.pg.keyboard.type(line, delay=20)
            if i < 2: s.pg.keyboard.press("Enter")
        time.sleep(1)
        text = st().get("text") or ""
        check("three typed lines are in the document", all(l in text for l in lines), text[-200:])
        # Enough lines that the document is taller than the window, then wheel down and up.
        for _ in range(30): s.pg.keyboard.press("Enter")
        s.hook("caret.docStart"); time.sleep(1)
        y0 = page_y()
        s.pg.mouse.move(x, y); s.pg.mouse.wheel(0, 600); time.sleep(1.2)
        y1 = page_y()
        check("wheel down scrolls the page", y1 < y0 - 50, (y0, y1))
        s.pg.mouse.wheel(0, -600); time.sleep(1.2)
        y2 = page_y()
        check("wheel up scrolls back", y2 > y1 + 50, (y1, y2))
        s.shot(f"{phase}-after-scroll")
        # A click back into the page still places the caret for typing.
        s.click_xy(x, y); time.sleep(0.4); s.pg.keyboard.type(f"Clicked {phase}", delay=20); time.sleep(0.8)
        check("typing after a click lands in the document", f"Clicked {phase}" in (st().get("text") or ""))
print(("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails else 0)
