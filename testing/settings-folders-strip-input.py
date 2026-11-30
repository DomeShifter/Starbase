#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 116: the sticky strip at the top of Settings > Folders names each section once.
Owner (ada): jump links Your folders / Server folders / Storage used, the current one bold, Back to top.
Normal user (bob): the one section name alone. Chromium or Firefox.
Run:  python3 testing/settings-folders-strip-input.py http://<host>:<port> --browser chromium|firefox [--width 640] [--shots DIR]  (STARBASE_THEME=light|dark)
Scrolls the Folders list with the mouse wheel, then reads the strip rect and the section targets from the hook."""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/f116-strip", env="", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
width = int(args[args.index("--width") + 1]) if "--width" in args else 1280   # theme: STARBASE_THEME=light|dark
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:300]})"), flush=True)
    if not ok: fails.append(n)

for user, jumps in (("ada", 3), ("bob", 0)):
    with U.Session(br, base=base, outdir="shots") as s:
        s.sign_in(user); s.open("drive"); time.sleep(1.5)
        if width != 1280: s.pg.set_viewport_size({"width": width, "height": 800}); time.sleep(1.5)
        s.click_text("account:avatar"); time.sleep(0.5)
        s.click_text("Settings…")
        s.wait_for(lambda: "tab:Folders" in (s.snapshot().get("targets") or {}), secs=15)
        s.click_text("tab:Folders"); time.sleep(2)
        t = s.snapshot().get("targets") or {}
        check(f"{user}: strip hidden before scrolling", not U.dig(s.snapshot(), "account", "folders", "strip", "shown", default=True))
        s.pg.mouse.move(width // 2, 400)
        s.pg.mouse.wheel(0, 120); time.sleep(1)
        snap = s.snapshot(); t = snap.get("targets") or {}
        shown = U.dig(snap, "account", "folders", "strip", "shown", default=False)
        check(f"{user}: strip shown after scrolling" if jumps else f"{user}: no strip (one section, nothing to jump to)", bool(shown) == bool(jumps), U.dig(snap, "account", "folders", "strip"))
        n = sum(1 for k in t if k.startswith("settings:folders:jump:"))
        check(f"{user}: {jumps} jump links in the strip (members have none: one section, its name alone)", n == jumps, n)
        s.shot(f"{br}-{user}-strip-{width}-{os.environ.get('STARBASE_THEME', 'default')}")   # look: each name appears once in the strip, current one bold
print("RESULT", "FAIL" if fails else "PASS", fails)
sys.exit(1 if fails else 0)
