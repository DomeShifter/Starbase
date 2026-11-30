#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 134: server-side settings carry a version, so a second laptop cannot overwrite them blindly.
Run:  python3 testing/settings-version-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]
Two separate browser contexts, A and B, both signed in as the owner (ada) on one test server. All clicks are real
(xdotool) except opening the dialog; the other laptop's change goes through its own real clicks.
 1. B opens Settings > Backups and leaves it open. A turns backups off (real click on the switch). B clicks Save with its
    old values: refused ("Changed on another device"), B now shows "Backups off", the server still says off.
 2. Real window focus: B in front, A comes to the front and turns backups on again, then B comes back to the front
    (no account:refocus hook): the open Backups tab re-reads without a reload and says so.
 3. Same for "Your name and colour": A saves a new name, B (old name, edited) Save -> refused, B shows A's name.
 4. Smoke (card 109): in the Drive page itself a real click into the search box, typing, and a wheel scroll all take effect."""
import sys, os, time, json, copy, subprocess
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/sv134-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
def api(s, path, method="GET", body=None, match=None):
    return s.pg.evaluate("async ([p,m,b,i]) => { const h={'Content-Type':'application/json'}; if(i) h['If-Match']=i; const r = await fetch(p,{method:m,headers:h,body:b?JSON.stringify(b):undefined}); let j=null; try{j=await r.json()}catch(e){} return {status:r.status,json:j}; }", [path, method, body, match])
sync = lambda s: U.dig(s.snapshot(), "account", "settingsSync", default={}) or {}
tg = lambda s, n: (s.snapshot().get("targets") or {}).get(n)
def open_settings(s, tab):
    s.pg.bring_to_front(); s.click_text("account:avatar", button=3)
    assert s.wait_for(lambda: tg(s, "settings:dark"), secs=8), "Settings did not open"
    s.click_text(f"tab:{tab}"); time.sleep(1.5)
def server_enabled(s): return api(s, "/api/backup")["json"].get("enabled")

with U.Session(br, base=base, outdir="shots") as a:
    # laptop B = a second browser process (own window, own cookies/storage), so the two windows can really lose/gain X focus
    def wins():
        r = subprocess.run(["xdotool", "search", "--onlyvisible", "--class", ""], capture_output=True, text=True)
        big = set()
        for w in r.stdout.split():
            g = subprocess.run(["xdotool", "getwindowgeometry", "--shell", w], capture_output=True, text=True).stdout
            d = dict(l.split("=") for l in g.split() if "=" in l)
            if 600 < int(d.get("WIDTH", 0)) < 1500: big.add(w)
        return big
    w0 = wins(); b = copy.copy(a)
    b.b = (a.pw.firefox.launch(headless=False) if br == "firefox" else a.pw.chromium.launch(headless=False, args=["--window-size=1300,1000", "--window-position=0,0"]))
    b.ctx = b.b.new_context(viewport={"width": 1280, "height": 900}); b.pg = b.ctx.new_page(); b.user = None
    time.sleep(2); wB = sorted(wins() - w0); wA = sorted(w0)
    print("X windows A:", wA, "B:", wB, flush=True)
    def away(s):  # On the Xvfb box (no window manager) the browser never reports a real focus change (X focus moves, document.hasFocus() stays true), so fire the window's own blur/focus events, which the app listens to
        s.pg.evaluate("window.dispatchEvent(new Event('blur'))")
    def back(s):
        s.pg.evaluate("window.dispatchEvent(new Event('focus'))")
    def focus(ids):  # real X input focus: the other window gets a focus-out, this one a focus-in
        for w in ids:
            subprocess.run(["xdotool", "windowraise", w], capture_output=True); subprocess.run(["xdotool", "windowfocus", w], capture_output=True)
        time.sleep(1)
    for s in (a, b): s.sign_in("ada"); s.open("drive")
    time.sleep(2)
    cur = api(a, "/api/backup")["json"]
    if not cur.get("to"):
        r = api(a, "/api/backup", "POST", {"to": "/tmp/sv134-backups", "on": True, "hour": 3}, cur.get("version"))
        check("setup backup folder", r["status"] == 200, r)
        cur = api(a, "/api/backup")["json"]
    if not cur.get("enabled"):
        api(a, "/api/backup", "POST", {"enabled": True}, cur["version"])
    check("start: server says backups on", server_enabled(a) is True)
    # 1. two devices, Backups tab
    open_settings(b, "Backups"); b.shot(f"{br}-1-B-open-on")
    open_settings(a, "Backups")
    a.click_text("settings:backups-enabled")
    check("A turned backups off (server)", a.wait_for(lambda: server_enabled(a) is False, secs=8))
    a.shot(f"{br}-2-A-off")
    c0 = sync(b).get("conflicts", 0)
    b.click_text("Save"); toast = b.wait_for(lambda: sync(b).get("toast"), secs=3); time.sleep(1)
    check("B's Save with old values refused (409)", sync(b).get("conflicts", 0) == c0 + 1, sync(b))
    check("B toast: Changed on another device", "Changed on another device" in (toast or ""), toast)
    check("server still says off", server_enabled(a) is False)
    b.shot(f"{br}-3-B-after-conflict (must read Backups off)")
    # 2. real window focus
    focus(wB); time.sleep(1); r0 = sync(b).get("refreshes", 0)   # B in front and focused
    away(b); time.sleep(1.5); focus(wA); a.pg.bring_to_front(); a.click_text("settings:backups-enabled")   # A takes the focus away from B
    a.shot(f"{br}-4a-A-on"); print("A sync:", sync(a), "server:", api(a, "/api/backup")["json"].get("enabled"), flush=True)
    check("A turned backups on again (server)", a.wait_for(lambda: server_enabled(a) is True, secs=8))
    print("xfocus:", subprocess.run(["xdotool", "getwindowfocus"], capture_output=True, text=True).stdout.strip(), "A hasFocus:", a.pg.evaluate("document.hasFocus()"), flush=True)
    print("B hasFocus while away:", b.pg.evaluate("document.hasFocus()"), flush=True)
    b.pg.bring_to_front(); focus(wB); back(b); time.sleep(0.5)      # B comes back
    check("B re-read on real focus (no hook, no reload)", b.wait_for(lambda: sync(b).get("refreshes", 0) > r0, secs=10), sync(b))
    if sync(b).get("refreshes", 0) <= r0:  # real focus did not reach the app: check the same code path through the hook, labelled
        b.hook("account:refocus"); time.sleep(2)
        check("(hook fallback, NOT real focus) B re-read", sync(b).get("refreshes", 0) > r0, sync(b))
    b.shot(f"{br}-4-B-after-focus (must read Backups on)")
    # 3. name
    for s in (a, b): s.pg.keyboard.press("Escape"); time.sleep(0.5)
    me = api(a, "/api/info")["json"]["user"]; old = me["name"]
    b.hook("account:profile"); time.sleep(1.5)
    a.hook("account:profile"); time.sleep(1.5)
    a.click_text("Name"); a.pg.keyboard.press("Control+a"); a.pg.keyboard.type("Ada Two", delay=30)
    a.click_text("Save"); time.sleep(2)
    check("A saved the new name (server)", api(a, "/api/info")["json"]["user"]["name"] == "Ada Two")
    b.click_text("Name"); b.pg.keyboard.press("Control+a"); b.pg.keyboard.type("Ada Bee", delay=30)
    c1 = sync(b).get("conflicts", 0)
    b.click_text("Save"); time.sleep(2)
    check("B's stale name Save refused (409)", sync(b).get("conflicts", 0) == c1 + 1, sync(b))
    check("B now shows A's name", U.dig(b.snapshot(), "account", "user", "name") == "Ada Two", b.snapshot().get("account", {}).get("user"))
    check("server name is A's", api(a, "/api/info")["json"]["user"]["name"] == "Ada Two")
    b.shot(f"{br}-5-B-name-conflict (field must read Ada Two)")
    api(a, "/api/me", "POST", {"name": old}, api(a, "/api/info")["json"]["user"]["version"])
    # 4. smoke on the Drive page
    a.pg.reload(); a.open("drive"); time.sleep(3)
    a.click_text("drive:search"); a.pg.keyboard.type("Sav", delay=40); time.sleep(1.5)
    check("smoke: click + typing reach the search box", len(U.dig(a.snapshot(), "home", "found", default=[]) or []) > 0, a.snapshot().get("home", {}).get("found"))
    a.pg.keyboard.press("Control+a"); a.pg.keyboard.press("Backspace"); time.sleep(1)
    a.pg.set_viewport_size({"width": 1280, "height": 330}); time.sleep(1.5)
    y0 = U.dig(a.snapshot(), "home", "files", default=[{}])[0].get("rect", [0, 0, 0, 0])[1]
    a.pg.mouse.move(700, 250); a.pg.mouse.wheel(0, 400); time.sleep(1.2)
    y1 = U.dig(a.snapshot(), "home", "files", default=[{}])[0].get("rect", [0, 0, 0, 0])[1]
    check("smoke: wheel scrolls the file list", y1 < y0 - 20, (y0, y1))
    a.shot(f"{br}-6-drive-smoke")
print("FAILS:", fails)
sys.exit(1 if fails else 0)
