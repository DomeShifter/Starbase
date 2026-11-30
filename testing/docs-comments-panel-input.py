#!/usr/bin/env python3
"""Docs comments in the shared right-hand side panel (card #54 step 3), with real input.
Args: BASE_URL --browser chromium|firefox [--size 1600x900] [--shots DIR]
Uses the shared click library starbase_ui and the StarDocs test hook: commentsPanel {open,width,pushed},
commentsPaneOpen, pages. House targets: comments:panel, comments:close, comments:resize, comments:add (and
bar:comments, the toolbar's comments button). Not run yet when written: the verify helper runs it."""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/dcp-in", pyname="p.py", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http")); br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
tag = br; fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{tag}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("ada"); s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    def st():
        x = s.snapshot(); return {**x, **(x.get("shell") or {})}
    def panel(): return st().get("commentsPanel") or {}
    def tgt(n):
        t = (s.snapshot().get("targets") or {}).get(n); return t
    s.hook("text.insert", text="Some words to comment on"); s.hook("select.all"); time.sleep(0.5)
    s.click_text("bar:comments"); time.sleep(1.2); s.shot("1-open-empty")
    check("comments button opens the side panel", panel().get("open") is True, panel())
    s.shot("1b-empty-state")  # egui canvas text: judged on the screenshot, no DOM text
    w0 = panel().get("width", 0); check("opens at the shared width (360)", abs(w0 - 360) < 2, w0)
    check("wide window: page pushed aside", panel().get("pushed") is True, panel())
    # add a comment with the panel's own button, type, post
    s.click_text("comments:add"); time.sleep(1); s.shot("2-new-comment")
    s.key("i"); s.key("s"); time.sleep(0.5)
    s.click_xy(1194, 341); time.sleep(1); s.shot("3-posted")  # panel-card Comment pill (egui canvas, no target: fixed 1280x800 layout)
    s.click_xy(1100, 339); s.key("o"); s.key("k"); time.sleep(0.6); s.shot("3b-reply-typed")
    s.click_xy(1209, 386); time.sleep(1.2); s.shot("3c-replied")  # Reply pill
    s.click_xy(1198, 263); time.sleep(1.2); s.shot("4-resolved")  # Resolve check
    s.click_xy(1236, 263); time.sleep(1); s.shot("5-menu")  # More options
    s.click_xy(1217, 350); time.sleep(1.2); s.shot("6-deleted")  # Delete
    # resize edge: drag the left edge 100 px left, width grows; reload remembers it
    g = tgt("comments:resize")
    if g:
        x, y = g[0], g[1]; s.click_xy(x, y, settle=0.1)
        s.pg.mouse.move(x, y); s.pg.mouse.down(); s.pg.mouse.move(x - 100, y, steps=8); s.pg.mouse.up(); time.sleep(0.8)
        check("dragging the edge widens the panel", panel().get("width", 0) > w0 + 60, panel())
        w1 = panel().get("width", 0); u = s.pg.url; s.pg.goto(u if "test" in u else u + ("&" if "?" in u else "?") + "test"); time.sleep(6); s.wait_for(lambda: s.pg.evaluate("typeof stardocs!=='undefined'"), 30)
        check("width remembered after reload", abs(panel().get("width", 0) - w1) < 2, panel())
    else: check("resize target exists", False, "no comments:resize")
    # narrow window: the panel overlays instead of pushing the page
    s.pg.set_viewport_size({"width": 800, "height": 700}); time.sleep(1.5); s.shot("7-narrow")
    check("narrow window: panel overlays (page not pushed)", panel().get("open") is True and panel().get("pushed") is False, panel())
    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
    # close with the x
    c = tgt("comments:close")
    if c: s.click_xy(c[0], c[1]); time.sleep(1)
    check("close button closes the panel", panel().get("open") is False and st().get("commentsPaneOpen") is False, panel())
print("DONE", "FAILS: " + ", ".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
