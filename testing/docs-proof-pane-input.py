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
    s.ctx.close(); s.ctx = s.b.new_context(viewport={"width": W, "height": H}); U.set_theme(s.ctx, dark); s.pg = s.ctx.new_page()
    s.sign_in("ada"); s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    call = lambda e: s._call("stardocs." + e)
    def body(): return (s.snapshot("text") or "")
    # Positions from the 1280 shot of the pane (no suggestions for the made-up word): Ignore Once, Change...
    IGNORE, CHANGE = (960, 325), (952, 451)
    if W < 1000: IGNORE, CHANGE = (W - 320, 325), (W - 328, 451)
    for i, (button, xy) in enumerate([("Ignore Once", IGNORE), ("Change...", CHANGE)]):
        word = "zqcardproof" + "ab"[i]
        s.key("ctrl+a"); call(f'type("The {word} cat.")'); time.sleep(1)
        s.hook("review.spelling"); s.wait_text("Not in Dictionary", 15); time.sleep(1)
        s.shot(f"before-{i}-{br}-{W}{'-dark' if dark else ''}")
        s.click_xy(*xy); time.sleep(1.5)
        s.shot(f"after-{i}-{br}-{W}{'-dark' if dark else ''}")
        t = body(); check(f"{button}: text kept", f"The {word} cat." in str(t), t)
        st = str(s.snapshot())
        if i == 0: check("Ignore Once: pane moved on", "Not in Dictionary" not in st, "")
        else:
            try:
                s.wait_text("Change to:", 5); ok = True
            except Exception:
                ok = False
            check("Change...: Change to field shows", ok, "")
        s.key("Escape")
sys.exit(1 if fails else 0)
