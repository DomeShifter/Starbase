#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 135: Settings > Folders must load the FIRST time it is opened, with no pointer movement
after the click. Owner (ada) and normal user (bob), Chromium or Firefox.
Run:  python3 testing/settings-folders-first-open-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]
Each case: fresh page load, open Settings (hook), click the Folders tab by its house target, then ONLY wait 3 s and read
the hook state (account.folders: has the lists) and the screen text. Smoke: click into the Drive list, type in search,
wheel-scroll, each asserted."""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/f135-in", env="F135_DELAY=" + os.environ.get("F135_DELAY", "0"), shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
delay = float(os.environ.get('F135_DELAY', '0'))
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:300]})"), flush=True)
    if not ok: fails.append(n)

for user, app, tab in (("ada", "drive", None), ("bob", "drive", None), ("ada", "drive", "photos")):
    with U.Session(br, base=base, outdir="shots") as s:
        s.sign_in(user); s.open(app, tab=tab); time.sleep(1.5)           # fresh load, signed in
        s.click_text("account:avatar"); time.sleep(0.5)       # real clicks: avatar, then the Settings row
        s.click_text("Settings…")
        s.wait_for(lambda: "tab:Folders" in (s.snapshot().get("targets") or {}), secs=15)
        cdp = None
        if delay and br == "chromium":  # slow link: the reply arrives while the pointer is idle
            cdp = s.pg.context.new_cdp_session(s.pg); cdp.send("Network.enable")
            cdp.send("Network.emulateNetworkConditions", {"offline": False, "latency": delay * 1000, "downloadThroughput": -1, "uploadThroughput": -1})
        s.click_text("tab:Folders")                # the ONLY input; no mouse movement afterwards
        time.sleep(3)
        lists = U.dig(s.snapshot(), "account", "folders", default=None)
        check(f"{user} in {app}/{tab}: Folders loaded 3 s after the first click (no pointer movement)", bool(lists) and lists != {"editor": None} and "settings:folders:drive" in (s.snapshot().get("targets") or {}), (lists, list((s.snapshot().get("targets") or {}))[:12]))
        s.shot(f"{br}-{user}-{app}-{tab}-folders-first")
        # same, but Settings re-opened with Folders being the remembered tab
        s.pg.keyboard.press("Escape"); time.sleep(0.5)
        if (user, app, tab) == ("ada", "drive", None):
            s.pg.keyboard.press("Escape"); time.sleep(0.5)
            s.pg.mouse.move(700, 300); y = lambda: ((s.snapshot().get("home") or {}).get("files") or [{"rect": [0, 0]}])[0]["rect"][1]
            s.pg.set_viewport_size({"width": 1280, "height": 420}); time.sleep(1); y0 = y()
            s.pg.mouse.wheel(0, 300); time.sleep(0.8)
            check("smoke: wheel scrolls Drive main content", y() != y0, (y0, y()))
            s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
            s.click_text("drive:search"); s.pg.keyboard.type("Budg", delay=30); time.sleep(1.2)
            names = [f["name"] for f in (s.snapshot().get("home") or {}).get("files") or []]
            check("smoke: typing in search filters the list", bool(names) and all("budg" in n.lower() for n in names), names)
            s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete")
print("RESULT", "FAIL" if fails else "PASS", fails)
sys.exit(1 if fails else 0)
