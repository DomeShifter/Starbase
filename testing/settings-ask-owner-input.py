#!/usr/bin/env python3
# Last updated: 2026-12-01
"""Real input for card 118: Settings > Folders shows 'Need a folder that isn't listed? Ask the owner of this server.'
to a normal user (bob) and NOT to the owner (ada). Chromium or Firefox; also clicks in the panel and wheel-scrolls it.
Run:  python3 testing/settings-ask-owner-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]"""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/c118-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:300]})"), flush=True)
    if not ok: fails.append(n)
for user, expect in (("bob", True), ("ada", False)):
    with U.Session(br, base=base, outdir="shots") as s:
        s.sign_in(user); s.open("drive"); time.sleep(1.5)
        s.click_text("account:avatar"); time.sleep(0.5); s.click_text("Settings…")
        s.wait_for(lambda: "tab:Folders" in (s.snapshot().get("targets") or {}), secs=15)
        s.click_text("tab:Folders"); time.sleep(3)
        t = s.snapshot().get("targets") or {}
        check(f"{user}: ask-owner line {'shown' if expect else 'hidden'}", ("settings:folders:ask-owner" in t) == expect, [k for k in t if "folders" in k])
        if expect:
            r = t["settings:folders:ask-owner"]["rect"] if isinstance(t["settings:folders:ask-owner"], dict) else t["settings:folders:ask-owner"]
            check("line sits inside the window", 0 <= r[0] < 1280 and 0 <= r[1] < 800, r)
        s.shot(f"{br}-{user}-folders")
        s.pg.mouse.move(640, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.8)   # scroll the panel
        s.shot(f"{br}-{user}-folders-scrolled")
        s.pg.mouse.click(640, 400); time.sleep(0.5)                              # click in the panel
        check(f"{user}: panel still open after click + scroll", "tab:Folders" in (s.snapshot().get("targets") or {}))
print("RESULT", "FAIL" if fails else "PASS", fails)
sys.exit(1 if fails else 0)
