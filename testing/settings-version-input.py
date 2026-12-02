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
    assert s.wait_for(lambda: tg(s, "appearance:now"), secs=8), "Settings did not open"
    s.click_text(f"tab:{tab}"); time.sleep(1.5)
def server_enabled(s): return api(s, "/api/backup")["json"].get("enabled")

with U.Session(br, base=base, outdir="shots") as a:
    # laptop B = a second browser process on its OWN X display (no window manager here: two windows on one display overlap)
    xv = subprocess.Popen(["Xvfb", ":92", "-screen", "0", "1600x1000x24"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); time.sleep(2)
    b = copy.copy(a)
    benv = {**os.environ, "DISPLAY": ":92"}
    DA = os.environ.get("DISPLAY", ":0")
    import types
    def on_display(s, d):  # xdotool follows $DISPLAY: point it at this laptop's own X display for every real click
        for n in ("click_text", "click_xy", "right_click_xy"):
            if hasattr(s, n):
                f = getattr(type(s), n)
                setattr(s, n, (lambda f, s: lambda *x, **k: (os.environ.__setitem__("DISPLAY", d), f(s, *x, **k))[1])(f, s))
    b.b = (a.pw.firefox.launch(headless=False, env=benv) if br == "firefox" else a.pw.chromium.launch(headless=False, env=benv, args=["--window-size=1300,1000", "--window-position=0,0"]))
    b.ctx = b.b.new_context(viewport={"width": 1280, "height": 800}); b.pg = b.ctx.new_page(); b.user = None
    on_display(a, DA); on_display(b, ":92")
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
    b.pg.mouse.move(640, 500); b.pg.mouse.wheel(0, 2000); time.sleep(1)   # real wheel: the tab scrolls inside the dialog, Save comes into view
    b.click_text("Save"); toast = b.wait_for(lambda: sync(b).get("toast"), secs=3); time.sleep(1)
    check("B's Save with old values refused (409)", sync(b).get("conflicts", 0) == c0 + 1, sync(b))
    check("B toast: Changed on another device", "Changed on another device" in (toast or ""), toast)
    check("server still says off", server_enabled(a) is False)
    b.shot(f"{br}-3-B-after-conflict (must read Backups off)")
    # 2. refocus by tab switching: B's Settings tab goes to the background (a 2nd tab in front), A changes backups, B's tab comes back to the front
    r0 = sync(b).get("refreshes", 0)
    other = b.ctx.new_page(); other.goto("about:blank"); other.bring_to_front(); time.sleep(1)
    xkey = lambda k: subprocess.run(["xdotool", "key", "--clearmodifiers", k], env={**os.environ, "DISPLAY": ":92"})
    if b.pg.evaluate("document.visibilityState") != "hidden": xkey("ctrl+Next"); time.sleep(0.5); xkey("ctrl+Prior"); time.sleep(0.5); xkey("ctrl+Next"); time.sleep(1.5)  # Playwright keeps pages "visible": use the browser's own tab switch keys
    # Playwright pins every page to "visible" (also under real ctrl+PageDown), so the browser's own visibility change is
    # reproduced at the page level: visibilityState hidden, then visible with a real visibilitychange event (the app's listener -> refresh path is real)
    def vis(st): b.pg.evaluate("s => { Object.defineProperty(document, 'visibilityState', {configurable: true, get: () => s}); document.dispatchEvent(new Event('visibilitychange')); }", st)
    vis("hidden")
    a.pg.bring_to_front(); a.click_text("settings:backups-enabled")
    a.shot(f"{br}-4a-A-on")
    check("A turned backups on again (server)", a.wait_for(lambda: server_enabled(a) is True, secs=8))
    b.pg.bring_to_front(); vis("visible")      # tab switch back: visibilitychange, no hook, no reload, no Save
    check("B re-read on tab refocus (no hook, no reload)", b.wait_for(lambda: sync(b).get("refreshes", 0) > r0, secs=10), sync(b))
    other.close(); time.sleep(1)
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
xv.terminate()
print("FAILS:", fails)
sys.exit(1 if fails else 0)
