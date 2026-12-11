#!/usr/bin/env python3
"""Card 142 step 4, review r3 M1 real-browser check: "Only on this computer" belongs to the person who turned it on.
Real server, real browser, real clicks (account:avatar, appearance:here, appearance:scheme:dark, Save). Painted state is
read from the app's test state (account.scheme: choice / only_here), never from page text.
  setup + positive control: person A (account Light) turns the switch on and picks Dark: A's page shows Dark, switch on,
      the server still holds Light
  (a) A signs out, B (empty account) signs in on the same browser: switch off for B, B sees Match system (the default)
  (b) C (account Light) signs in on the same browser: switch off, C sees Light
  (c) A signs in again: A's switch is on and A's local Dark is back; A's account still Light
  (d) two tabs: A's second tab shows A's Dark; B signs in and only the second tab reloads: it shows the default, and
      A's stale first tab never writes A's Dark over it
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s4-here-input.py
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, sys, time
from starbase_browser import session, _login
from starbase_ui import click_target, wait_target

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok

def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.4)
    return None

H = "(window.starsheets||window.stardocs||window.starslides)"
def state(p):
    p.wait_for_function(f"!!{H}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.state())")).get("ok") or {}
def eng(p): return state(p).get("settings") or {}
def ask(p): return state(p).get("settings_ask") or {}
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def sscheme(ctx): return ((server(ctx).get("scheme")) or {}).get("v")
def local(p): return p.evaluate("localStorage.getItem('starbase.scheme')")
def local_from(p): return p.evaluate("localStorage.getItem('starbase.scheme.from')")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def seed_js(word):
    # only the first page load of this context: a reload must keep whatever the app did to the stored choice
    return ("try{if(!localStorage.getItem('c142seed')){localStorage.setItem('c142seed','1');"
            f"localStorage.setItem('starbase.scheme','{word}');localStorage.setItem('starbase_drive_dark','{'1' if word == 'dark' else '0'}')}}}}catch(e){{}}")

def new_ctx(s, user, pw, word):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    c.add_init_script(seed_js(word))
    _login(c, s.base, user, pw)
    return c

def person(s, tag):
    user = "c142s4%s%s" % (tag, str(int(time.time()))[-6:])
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers={"Content-Type": "application/json"})
    return user if r.ok else None

def put(ctx, word):
    r = ctx.request.post(BASE + "/api/me/settings", data=json.dumps({"changes": {"scheme": {"v": word, "t": int(time.time() * 1000)}}}), headers={"Content-Type": "application/json"})
    return r.ok

def open_drive(s, ctx):
    p = ctx.new_page(); s.goto("/?test", page=p); return p

def blind():
    print("INVALID: setup failed:", FAILS[-1:] or "?", flush=True); sys.exit(3)

def sc(p): return (state(p).get("account") or {}).get("scheme") or {}

def open_settings(p):
    click_target(p, "account:avatar", button=3)
    wait_target(p, "appearance:here", 20)

def as_person(s, ctx, p, user):
    _login(ctx, s.base, user, "bobpassword1")
    p.reload()
    return wait(lambda: eng(p).get("owner") == user, 60) is True

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    uA, uB, uC = person(s, "ha"), person(s, "hb"), person(s, "hc")
    if not check(None not in (uA, uB, uC), "setup: three fresh people", [uA, uB, uC]): blind()
    # No seeded local scheme: a fresh browser, so no one-time question holds the page.
    cX = s.browser.new_context(viewport={"width": 1300, "height": 900}); _login(cX, s.base, uA, "bobpassword1")
    if not check(put(cX, "light") and wait(lambda: sscheme(cX) == "light", 20) is True, "setup: A's account holds Light", server(cX)): blind()
    pX = open_drive(s, cX)
    if not check(wait(lambda: eng(pX).get("owner") == uA, 60) is True, "setup: the engine knows A", eng(pX)): blind()
    if not check(wait(lambda: sc(pX).get("choice") == "light", 30) is True, "setup: A's page follows A's account (Light)", sc(pX)): blind()
    open_settings(pX)
    click_target(pX, "appearance:here")
    check(wait(lambda: sc(pX).get("only_here") is True, 10) is True, "setup: A's switch is on", sc(pX))
    click_target(pX, "appearance:scheme:dark")
    click_target(pX, "Save")
    check(wait(lambda: sc(pX).get("choice") == "dark" and local(pX) == "dark", 15) is True, "control: A's page shows A's local Dark", [sc(pX), local(pX)])
    time.sleep(3)
    check(sscheme(cX) == "light", "control: A's account still holds Light (Dark is local only)", server(cX))
    snap(s, pX, f"c142s4h-{b}-a-switch-on")
    # (a) B, empty account
    if not check(as_person(s, cX, pX, uB), "(a) setup: the engine knows B", eng(pX)): blind()
    check(wait(lambda: sc(pX).get("only_here") is False and sc(pX).get("choice") == "system", 30) is True, "(a) B: switch off, Match system (not A's Dark)", sc(pX))
    time.sleep(2)
    check(sc(pX).get("choice") == "system" and local(pX) == "system" and sscheme(cX) is None, "(a) B stays on the default; nothing in B's account", [sc(pX), local(pX), server(cX)])
    snap(s, pX, f"c142s4h-{b}-b-defaults")
    # (b) C, saved Light
    _login(cX, s.base, uC, "bobpassword1")
    if not check(put(cX, "light"), "(b) setup: C's account holds Light"): blind()
    pX.reload()
    if not check(wait(lambda: eng(pX).get("owner") == uC, 60) is True, "(b) setup: the engine knows C", eng(pX)): blind()
    check(wait(lambda: sc(pX).get("only_here") is False and sc(pX).get("choice") == "light", 30) is True, "(b) C: switch off, C's own Light", sc(pX))
    # (c) A back
    if not check(as_person(s, cX, pX, uA), "(c) setup: the engine knows A again", eng(pX)): blind()
    check(wait(lambda: sc(pX).get("only_here") is True and sc(pX).get("choice") == "dark", 30) is True, "(c) A back: A's switch on, A's local Dark", sc(pX))
    check(sscheme(cX) == "light", "(c) A's account still Light", server(cX))
    snap(s, pX, f"c142s4h-{b}-a-back")
    # (d) two tabs
    pY = open_drive(s, cX)
    check(wait(lambda: eng(pY).get("owner") == uA and sc(pY).get("choice") == "dark" and sc(pY).get("only_here") is True, 60) is True, "(d) A's second tab: A's local Dark", sc(pY))
    _login(cX, s.base, uB, "bobpassword1")
    pY.reload()
    check(wait(lambda: eng(pY).get("owner") == uB and sc(pY).get("choice") == "system", 60) is True, "(d) B in tab 2: the default", sc(pY))
    time.sleep(5)
    check(local(pY) == "system" and sc(pY).get("choice") == "system", "(d) A's stale tab 1 did not write A's Dark over B's default", [local(pY), sc(pY), eng(pX).get("owner")])
    snap(s, pY, f"c142s4h-{b}-two-tabs")
    cX.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
