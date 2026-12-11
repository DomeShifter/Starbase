#!/usr/bin/env python3
"""Card 142 step 4 real-browser check: the one-time question about this computer's old choices.
Real server, real browser, real clicks on house::target names (settings_ask:use_account / settings_ask:keep_here).
Painted state is read from the app's test state (top-level settings_ask), never from page text.
  (a) old local choices differing from the account's: the question shows once; after answering and a reload it is not asked again
  (b) "Keep the ones here": the server then holds this computer's scheme
  (c) a fresh person, "Use my account's": this computer's scheme becomes the account's, the server is unchanged
  (d) the account is empty (James 11 Dec): nothing is asked, nothing is sent, this browser starts from the default (Match system)
  (e) after one person's account choice is written here (follow account), a second person with an empty account
      signs in on the same browser: not asked, their account stays empty, and they get the default, never the first person's
  (f) person A used it, signed out; person B WITH a saved scheme signs in on the same browser: B gets B's own
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s4-ask-input.py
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

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    # ---- (d) empty account: this computer's Light is ignored (not sent, not asked), default here
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)/(b)/(d)"): sys.exit(3)
    cA = new_ctx(s, u1, "bobpassword1", "light"); pA = open_drive(s, cA)
    if not check(wait(lambda: eng(pA).get("owner") == u1, 60) == True, "setup: the engine knows the person", eng(pA)): sys.exit(3)
    check(wait(lambda: ask(pA).get("settled") == u1, 30) is True, "(d) empty account: settled, nothing asked", ask(pA))
    check(ask(pA).get("asking") == [], "(d) empty account: the asking list is empty", ask(pA))
    check(wait(lambda: local(pA) == "system" and local_from(pA) == u1, 20) is True, "(d) empty account: this browser starts from the default", [local(pA), local_from(pA)])
    time.sleep(3)
    check(sscheme(cA) is None, "(d) empty account: nothing copied into the account", server(cA))
    # positive control for the server read: a value put there is seen
    if not check(put(cA, "light") and wait(lambda: sscheme(cA) == "light", 20) is True, "(d) control: the server read sees a saved light", server(cA)): sys.exit(3)
    # ---- (a) another computer (fresh context) with Dark: asked once
    cB = new_ctx(s, u1, "bobpassword1", "dark"); pB = open_drive(s, cB)
    got = wait(lambda: ask(pB).get("asking"), 60)
    check(got == ["scheme"], "(a) different old choice: the question lists the colour scheme", ask(pB))
    wait_target(pB, "settings_ask:keep_here", 20); wait_target(pB, "settings_ask:use_account", 20)
    snap(s, pB, f"c142s4-{b}-question")
    check(sscheme(cA) == "light", "(a) nothing written to the account while asking", server(cA))
    # (b) keep the ones here
    click_target(pB, "settings_ask:keep_here")
    check(wait(lambda: sscheme(cA) == "dark", 20) is True, "(b) Keep the ones here: the server holds this computer's scheme (dark)", server(cA))
    check(wait(lambda: ask(pB).get("settled") == u1 and ask(pB).get("asking") == [], 20) is True, "(a) answered: settled, nothing asked", ask(pB))
    pB.reload(); wait(lambda: eng(pB).get("owner") == u1, 60); time.sleep(3)
    check(ask(pB).get("asking") == [] and ask(pB).get("settled") == u1, "(a) after a reload it is not asked again", ask(pB))
    check(local(pB) == "dark" and sscheme(cA) == "dark", "(b) after the reload both still say dark", [local(pB), server(cA)])
    snap(s, pB, f"c142s4-{b}-after-keep")
    # ---- (c) fresh person, use the account's
    u2 = person(s, "c")
    if not check(u2 is not None, "setup: a fresh person for (c)"): sys.exit(3)
    cC = new_ctx(s, u2, "bobpassword1", "light")
    if not check(put(cC, "light") and wait(lambda: sscheme(cC) == "light", 30) is True, "(c) setup: the account holds light", server(cC)): sys.exit(3)
    cD = new_ctx(s, u2, "bobpassword1", "dark"); pD = open_drive(s, cD)
    check(wait(lambda: ask(pD).get("asking") == ["scheme"], 60) is True, "(c) fresh person, other computer with dark: asked", ask(pD))
    check(local(pD) == "dark", "(c) before answering this computer still says dark", local(pD))
    click_target(pD, "settings_ask:use_account")
    check(wait(lambda: local(pD) == "light", 20) is True, "(c) Use my account's: this computer's scheme is now light", local(pD))
    check(sscheme(cC) == "light", "(c) the account is unchanged (light)", server(cC))
    check(wait(lambda: ask(pD).get("settled") == u2, 20) is True, "(c) answered: settled", ask(pD))
    pD.reload(); wait(lambda: eng(pD).get("owner") == u2, 60); time.sleep(3)
    check(ask(pD).get("asking") == [] and local(pD) == "light", "(c) after a reload: not asked again, still light", [ask(pD), local(pD)])
    snap(s, pD, f"c142s4-{b}-after-use-account")
    # ---- (e) same browser as (d): u1's account (dark since (b)) is followed here, then a second person
    # with an empty account signs in on this browser
    pA.reload(); wait(lambda: eng(pA).get("owner") == u1, 60)
    check(wait(lambda: local(pA) == "dark" and local_from(pA) == u1, 30) is True, "(e) setup: u1's account scheme followed here and marked as u1's", [local(pA), local_from(pA)])
    u3 = person(s, "e")
    if not check(u3 is not None, "setup: a second person for (e)"): sys.exit(3)
    _login(cA, s.base, u3, "bobpassword1")
    pA.reload()
    check(wait(lambda: eng(pA).get("owner") == u3, 60) is True, "(e) setup: the engine knows the second person", eng(pA))
    check(wait(lambda: ask(pA).get("settled") == u3, 30) is True and ask(pA).get("asking") == [], "(e) second person: settled, not asked", ask(pA))
    time.sleep(3)
    check(sscheme(cA) is None, "(e) second person's account stays empty of a scheme", server(cA))
    check(wait(lambda: local(pA) == "system" and local_from(pA) == u3, 20) is True, "(e) second person gets the default, not the first person's dark", [local(pA), local_from(pA)])
    snap(s, pA, f"c142s4-{b}-second-person")
    # ---- (f) a third person WITH a saved scheme (light) signs in on the same browser: gets their own
    pA.reload(); wait(lambda: eng(pA).get("owner") == u3, 60)
    u4 = person(s, "f")
    if not check(u4 is not None, "setup: a person for (f)"): sys.exit(3)
    _login(cA, s.base, u4, "bobpassword1")
    if not check(put(cA, "light") and wait(lambda: sscheme(cA) == "light", 20) is True, "(f) setup: the account holds light", server(cA)): sys.exit(3)
    pA.reload()
    check(wait(lambda: eng(pA).get("owner") == u4, 60) is True, "(f) setup: the engine knows the person", eng(pA))
    check(wait(lambda: local(pA) == "light" and local_from(pA) == u4, 30) is True, "(f) person with saved choices gets their own (light)", [local(pA), local_from(pA)])
    check(ask(pA).get("asking") == [], "(f) not asked", ask(pA))
    for c in (cA, cB, cC, cD): c.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
