#!/usr/bin/env python3
"""Card 142 step 5b real-browser check: compact mode follows the person's account; a Drive view choice clicked while
the settings are still loading survives.
Real server, real browser, real clicks on house targets ("toolbar:compact" in Sheets, "List" in Drive); two browser
profiles (contexts) for the same person stand for two computers. State is read from the app's test state
(compact, home.list, settings, settings_ask) and the server's /api/me/settings, never from page text.
  (a) menus hidden in a sheet on computer A: the account holds compact=true
  (b) computer B (a second profile, nothing stored) opens the sheet with the menus hidden, no click; menus shown on B
      show on A after a reload
  (c) a person asked in step 5 (marker lists the six rows, not compact) whose computer has menus hidden (old key,
      account never chose): asked about compact only; a person with the same marker and nothing stored: never asked
  (d) review 896 LOW: menus hidden in a sheet while the one-time question waits (file open, so it is not drawn):
      not asked about, and after "Use my account's" on the Drive home the account holds compact=true
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s5b-compact-input.py
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, secrets, sys, time
from urllib.parse import quote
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

H = "window.starsheets"
def state(p):
    p.wait_for_function(f"!!{H}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.state())")).get("ok") or {}
def eng(p): return state(p).get("settings") or {}
def ask(p): return state(p).get("settings_ask") or {}
def lst(p): return (state(p).get("home") or {}).get("list")
def compact(p): return state(p).get("compact")
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def sval(ctx, name): return ((server(ctx).get(name)) or {}).get("v")
def lget(p, k): return p.evaluate(f"localStorage.getItem('{k}')")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def seed_js(items):
    sets = "".join(f"localStorage.setItem('{k}',{json.dumps(v)});" for k, v in items.items())
    return f"try{{if(!localStorage.getItem('c142s5bseed')){{localStorage.setItem('c142s5bseed','1');{sets}}}}}catch(e){{}}"

def new_ctx(s, user, seed=None):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    if seed: c.add_init_script(seed_js(seed))
    _login(c, s.base, user, "bobpassword1")
    return c

def person(s, tag):
    user = "c142s5b%s%s" % (tag, str(int(time.time()))[-6:])
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers={"Content-Type": "application/json"})
    return user if r.ok else None

def put(ctx, changes):
    t = int(time.time() * 1000)
    r = ctx.request.post(BASE + "/api/me/settings", data=json.dumps({"changes": {k: {"v": v, "t": t} for k, v in changes.items()}}), headers={"Content-Type": "application/json"})
    return r.ok

def open_page(s, ctx, user, path="/?test", must=True):
    p = ctx.new_page(); s.goto(path, page=p)
    ok = wait(lambda: eng(p).get("owner") == user, 60) is True
    if must and not check(ok, f"setup: the engine knows {user}", eng(p)): sys.exit(3)
    return p

SLICE5 = json.dumps(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope"])

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    # ---- (a) computer A: a sheet of the person's own, real click on the compact arrow
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)/(b)"): sys.exit(3)
    cA = new_ctx(s, u1)
    r = cA.request.post(BASE + f"/api/new?kind=sheet&name={quote(s.unique('c142s5b-' + b))}&token=s5b{secrets.token_hex(4)}")
    sid = (r.json() or {}).get("id") if r.ok else None
    if not check(bool(sid), "setup: a sheet for (a)/(b)", r.status): sys.exit(3)
    pA = open_page(s, cA, u1, f"/?file={sid}&test")
    check(wait(lambda: compact(pA) is False, 30) is True, "(a) setup: menus shown (never chosen)", compact(pA))
    wait_target(pA, "toolbar:compact", 30); click_target(pA, "toolbar:compact")
    check(wait(lambda: compact(pA) is True, 10) is True, "(a) the click hides the menus on A", compact(pA))
    check(wait(lambda: sval(cA, "compact") is True, 20) is True, "(a) the account holds compact=true", server(cA))
    check(lget(pA, "starbase.compact.sheets") is None, "(a) nothing kept in this browser's old key", lget(pA, "starbase.compact.sheets"))
    snap(s, pA, f"c142s5b-{b}-a-compact")
    # ---- (b) computer B: same person, a second profile, nothing stored
    cB = new_ctx(s, u1); pB = open_page(s, cB, u1, f"/?file={sid}&test")
    check(wait(lambda: compact(pB) is True, 30) is True, "(b) computer B opens the sheet with the menus hidden, no click", compact(pB))
    snap(s, pB, f"c142s5b-{b}-b-compact")
    wait_target(pB, "toolbar:compact", 30); click_target(pB, "toolbar:compact")
    check(wait(lambda: compact(pB) is False, 10) is True, "(b) the click shows the menus on B", compact(pB))
    check(wait(lambda: sval(cB, "compact") is False, 20) is True, "(b) the account holds compact=false", server(cB))
    pA.reload(); wait(lambda: eng(pA).get("owner") == u1, 60)
    check(wait(lambda: compact(pA) is False, 30) is True, "(b) A shows the menus after a reload", compact(pA))
    # ---- (c) asked in step 5: compact only, and only when this computer holds its own value
    u2 = person(s, "c")
    if not check(u2 is not None, "setup: a fresh person for (c)"): sys.exit(3)
    cC0 = new_ctx(s, u2)
    if not check(put(cC0, {"drive.view": "list"}) and wait(lambda: sval(cC0, "drive.view") == "list", 20) is True, "(c) setup: the account holds list"): sys.exit(3)
    cC = new_ctx(s, u2, {f"starbase.settings.asked.{u2}": SLICE5, "starbase.compact.sheets": "1", "starsheets_home_list": "0"}); pC = open_page(s, cC, u2)
    check(wait(lambda: (ask(pC).get("asking") or []) == ["compact"], 60) is True, "(c) asked about compact mode only", ask(pC))
    wait_target(pC, "settings_ask:use_account", 20)
    snap(s, pC, f"c142s5b-{b}-c-question")
    click_target(pC, "settings_ask:use_account")
    check(wait(lambda: ask(pC).get("settled") == u2, 20) is True, "(c) settled after the answer", ask(pC))
    check(lget(pC, "starbase.compact.sheets") is None, "(c) the old compact key is cleared after the answer", lget(pC, "starbase.compact.sheets"))
    check("compact" in (lget(pC, f"starbase.settings.asked.{u2}") or ""), "(c) the marker names compact now", lget(pC, f"starbase.settings.asked.{u2}"))
    time.sleep(3)
    check(sval(cC, "compact") is None, "(c) Use my account's: nothing sent", server(cC))
    cC2 = new_ctx(s, u2, {f"starbase.settings.asked.{u2}": SLICE5}); pC2 = open_page(s, cC2, u2)
    check(wait(lambda: ask(pC2).get("settled") == u2, 30) is True and ask(pC2).get("asking") == [], "(c) nothing stored here: never asked", ask(pC2))
    # ---- (d) review 896 LOW: a choice made while the one-time question waits (a file is open, so the question is not
    #      drawn and the engine holds) survives the answer and goes to the account
    u3 = person(s, "d")
    if not check(u3 is not None, "setup: a fresh person for (d)"): sys.exit(3)
    cD0 = new_ctx(s, u3)
    if not check(put(cD0, {"drive.view": "grid", "scheme": "dark"}) and wait(lambda: sval(cD0, "drive.view") == "grid", 20) is True, "(d) setup: the account holds grid"): sys.exit(3)
    r = cD0.request.post(BASE + f"/api/new?kind=sheet&name={quote(s.unique('c142s5b-d-' + b))}&token=s5b{secrets.token_hex(4)}")
    sid2 = (r.json() or {}).get("id") if r.ok else None
    if not check(bool(sid2), "setup: a sheet for (d)", r.status): sys.exit(3)
    cD = new_ctx(s, u3, {"starsheets_home_list": "1"}); pD = open_page(s, cD, u3, f"/?file={sid2}&test")
    if not check(wait(lambda: (ask(pD).get("asking") or []) == ["drive.view"], 60) is True, "(d) setup: the question waits (asking drive.view)", ask(pD)): sys.exit(3)
    wait_target(pD, "toolbar:compact", 30); click_target(pD, "toolbar:compact")
    check(wait(lambda: compact(pD) is True, 10) is True, "(d) the click hides the menus while the question waits", compact(pD))
    time.sleep(3)
    check(sval(cD, "compact") is None, "(d) nothing sent while the question waits", server(cD))
    snap(s, pD, f"c142s5b-{b}-d-waiting")
    # back to Drive in-page (a reload would lose the early choice): logo box from bar_boxes, then the switcher's Drive item
    lb = wait(lambda: (state(pD).get("bar_boxes") or {}).get("logo"), 20)
    if not check(bool(lb), "setup: the sheet's top bar reports the logo box", state(pD).get("bar_boxes")): sys.exit(3)
    pD.mouse.click(lb[0] + lb[2] / 2, lb[1] + lb[3] / 2); time.sleep(1)
    click_target(pD, "Drive")
    check(wait(lambda: "settings_ask:use_account" in ((state(pD).get("targets") or {})), 30) is not None, "(d) on the Drive home the question shows", ask(pD))
    check((ask(pD).get("asking") or []) == ["drive.view"], "(d) the choice made while waiting is not asked about", ask(pD))
    click_target(pD, "settings_ask:use_account")
    check(wait(lambda: ask(pD).get("settled") == u3, 20) is True, "(d) settled after the answer", ask(pD))
    check(wait(lambda: sval(cD, "compact") is True, 20) is True, "(d) the account holds compact=true (the click wins)", server(cD))
    check(sval(cD, "drive.view") == "grid" and lst(pD) is False, "(d) Use my account's: Drive shows the account's Grid", [server(cD), lst(pD)])
    pD.goto(BASE + f"/?file={sid2}&test"); wait(lambda: eng(pD).get("owner") == u3, 60)
    check(wait(lambda: compact(pD) is True, 30) is True, "(d) the sheet opens with the menus hidden after a reload", compact(pD))
    snap(s, pD, f"c142s5b-{b}-d-after")
    for c in (cA, cB, cC0, cC, cC2, cD0, cD): c.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
