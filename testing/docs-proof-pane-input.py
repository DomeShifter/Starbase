#!/usr/bin/env python3
"""Card 107 real input: the Spelling and grammar pane's buttons, clicked with the mouse.
   docs-proof-pane-input.py <ready-url> --browser chromium|firefox [--size 1280x800] [--dark] [--shots DIR]"""
import os, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args + ["--remote"], rd="/tmp/dpp-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http")); br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
W, H = map(int, (args[args.index("--size") + 1] if "--size" in args else "1280x800").split("x"))
dark = "--dark" in args; tag = f"{br} {W}x{H}{' dark' if dark else ''}"; fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{tag}] {n}" + ("" if ok else f" ({str(d)[:300]})"), flush=True)
    if not ok: fails.append(n)
with U.Session(br, base=base, outdir="shots", theme="dark" if dark else "light") as s:
    s.ctx.close(); s.ctx = s.b.new_context(viewport={"width": W, "height": H}); s.pg = s.ctx.new_page()
    s.sign_in("ada"); s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    call = lambda e: s._call("stardocs." + e)
    def body(): return (s.snapshot("text") or "")
    for i, button in enumerate(["Ignore Once", "Ignore All", "Add to Dictionary", "the"]):
        word = "teh" if button == "the" else "zqcardproof" + "abc"[i]
        s.key("ctrl+a"); call(f'type("The {word} cat.")'); time.sleep(1)
        s.hook("review.spelling"); s.wait_text("Not in Dictionary", 15); time.sleep(1)
        if i == 0: s.shot(f"pane-{br}-{W}{'-dark' if dark else ''}")
        s.click_text(button); time.sleep(1.5)
        want = "The the cat." if button == "the" else f"The {word} cat."
        t = body(); check(f"{button}: text", want in str(t), t)
        if button != "the": check(f"{button}: pane moved on", "Not in Dictionary" not in str(s.snapshot()), "")
        s.key("Escape")
sys.exit(1 if fails else 0)
