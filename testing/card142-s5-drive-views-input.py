#!/usr/bin/env python3
"""Card 142 step 5 real-browser check: Drive's view choices follow the person's account.
Real server, real browser, real clicks on Drive's view buttons (house targets "List" / "Grid"); two browser
profiles (contexts) for the same person stand for two computers. State is read from the app's test state
(home.list, settings, settings_ask) and the server's /api/me/settings, never from page text.
  (a) List chosen on computer A: the account holds drive.view=list
  (b) computer B (a second profile, nothing stored) opens in List view without a click; Grid chosen on B shows on A after a reload
  (c) a person whose account has no saved choices, on a computer holding old Drive choices (List): Drive shows the
      default (Grid), nothing is asked, nothing is copied into the account, and the old keys are cleared
  (d) "Only on this computer" (the person's own switch, dark here, account light) keeps this computer's scheme while
      the Drive view follows the account
  (e) old Drive choice (Grid) differing from the account's (List): the one-time question lists it; Keep the ones
      here makes it the account's; the old key is cleared
  (f) review r1 M1: a person who answered step 4's question (old marker "1", colour scheme only) with an old Drive
      choice (List) here is asked about the Drive row only, the old key stays while the question waits, and Use my
      account's clears it then (nothing sent; the marker now names every row)
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s5-drive-views-input.py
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

H = "window.starsheets"
def state(p):
    p.wait_for_function(f"!!{H}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.state())")).get("ok") or {}
def eng(p): return state(p).get("settings") or {}
def ask(p): return state(p).get("settings_ask") or {}
def lst(p): return (state(p).get("home") or {}).get("list")
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def sval(ctx, name): return ((server(ctx).get(name)) or {}).get("v")
def lget(p, k): return p.evaluate(f"localStorage.getItem('{k}')")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def seed_js(items):
    # only the first page load of this context ("an old computer"): a reload keeps what the app did since
    sets = "".join(f"localStorage.setItem('{k}','{v}');" for k, v in items.items())
    return f"try{{if(!localStorage.getItem('c142s5seed')){{localStorage.setItem('c142s5seed','1');{sets}}}}}catch(e){{}}"

def new_ctx(s, user, seed=None):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    if seed: c.add_init_script(seed_js(seed))
    _login(c, s.base, user, "bobpassword1")
    return c

def person(s, tag):
    user = "c142s5%s%s" % (tag, str(int(time.time()))[-6:])
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers={"Content-Type": "application/json"})
    return user if r.ok else None

def put(ctx, changes):
    t = int(time.time() * 1000)
    r = ctx.request.post(BASE + "/api/me/settings", data=json.dumps({"changes": {k: {"v": v, "t": t} for k, v in changes.items()}}), headers={"Content-Type": "application/json"})
    return r.ok

def open_drive(s, ctx, user):
    p = ctx.new_page(); s.goto("/?test", page=p)
    if not check(wait(lambda: eng(p).get("owner") == user, 60) is True, f"setup: the engine knows {user}", eng(p)): sys.exit(3)
    return p

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    # ---- (a) computer A, real click on List
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)/(b)"): sys.exit(3)
    cA = new_ctx(s, u1); pA = open_drive(s, cA, u1)
    check(wait(lambda: lst(pA) is False, 20) is True, "(a) setup: Drive starts in Grid (default)", lst(pA))
    wait_target(pA, "List", 30); click_target(pA, "List")
    check(wait(lambda: lst(pA) is True, 10) is True, "(a) the click shows List on A", lst(pA))
    check(wait(lambda: sval(cA, "drive.view") == "list", 20) is True, "(a) the account holds drive.view=list", server(cA))
    snap(s, pA, f"c142s5-{b}-a-list")
    # ---- (b) computer B: same person, a second profile, nothing stored
    cB = new_ctx(s, u1); pB = open_drive(s, cB, u1)
    check(wait(lambda: lst(pB) is True, 30) is True, "(b) computer B opens in List without a click", lst(pB))
    snap(s, pB, f"c142s5-{b}-b-list")
    wait_target(pB, "Grid", 30); click_target(pB, "Grid")
    check(wait(lambda: sval(cB, "drive.view") == "grid", 20) is True, "(b) Grid on B: the account holds grid", server(cB))
    pA.reload(); wait(lambda: eng(pA).get("owner") == u1, 60)
    check(wait(lambda: lst(pA) is False, 30) is True, "(b) A shows Grid after a reload", lst(pA))
    # ---- (c) empty account on an old computer holding List + hidden Owner column
    u2 = person(s, "c")
    if not check(u2 is not None, "setup: a fresh person for (c)"): sys.exit(3)
    cC = new_ctx(s, u2, {"starsheets_home_list": "1", "starsheets_home_cols": "-owner,size=90"}); pC = open_drive(s, cC, u2)
    check(wait(lambda: ask(pC).get("settled") == u2, 30) is True and ask(pC).get("asking") == [], "(c) empty account: settled, nothing asked", ask(pC))
    check(wait(lambda: lst(pC) is False, 20) is True, "(c) empty account: Drive shows the default Grid, not the browser's List", lst(pC))
    cols = (state(pC).get("home") or {}).get("view_opts", {}).get("cols")
    check(cols == "size=90", "(c) every column shows; this screen's width stays", cols)
    time.sleep(3)
    check(sval(cC, "drive.view") is None and sval(cC, "drive.hidden_columns") is None, "(c) nothing copied into the account", server(cC))
    check(lget(pC, "starsheets_home_list") is None, "(c) the old List key is cleared (never offered to anyone)", lget(pC, "starsheets_home_list"))
    # ---- (d) Only on this computer: u1's own switch with Dark here, account Light; Drive view follows the account
    if not check(put(cA, {"scheme": "light", "drive.view": "list"}), "(d) setup: account light + list"): sys.exit(3)
    cD = new_ctx(s, u1, {f"starbase.scheme.here.{u1}": "dark", "starbase.scheme": "dark", "starbase.scheme.from": u1}); pD = open_drive(s, cD, u1)
    check(wait(lambda: lst(pD) is True, 30) is True, "(d) the Drive view follows the account (List)", lst(pD))
    check(wait(lambda: lget(pD, "starbase.scheme") == "dark", 10) is True, "(d) this computer keeps its own Dark", lget(pD, "starbase.scheme"))
    wait_target(pD, "Grid", 30); click_target(pD, "Grid")
    check(wait(lambda: sval(cD, "drive.view") == "grid", 20) is True, "(d) a view click still goes to the account", server(cD))
    check(lget(pD, f"starbase.scheme.here.{u1}") == "dark" and sval(cD, "scheme") == "light", "(d) the switch stays on; the account's scheme untouched", [lget(pD, f"starbase.scheme.here.{u1}"), sval(cD, "scheme")])
    snap(s, pD, f"c142s5-{b}-d-only-here")
    # ---- (e) old Drive choice differing from the account's: asked once, Keep the ones here
    u3 = person(s, "e")
    if not check(u3 is not None, "setup: a fresh person for (e)"): sys.exit(3)
    cE0 = new_ctx(s, u3)
    if not check(put(cE0, {"drive.view": "list"}) and wait(lambda: sval(cE0, "drive.view") == "list", 20) is True, "(e) setup: the account holds list"): sys.exit(3)
    cE = new_ctx(s, u3, {"starsheets_home_list": "0"}); pE = open_drive(s, cE, u3)
    check(wait(lambda: "drive.view" in (ask(pE).get("asking") or []), 60) is True, "(e) the question lists Drive's view", ask(pE))
    wait_target(pE, "settings_ask:keep_here", 20)
    snap(s, pE, f"c142s5-{b}-e-question")
    click_target(pE, "settings_ask:keep_here")
    check(wait(lambda: sval(cE, "drive.view") == "grid", 20) is True, "(e) Keep the ones here: the account holds grid", server(cE))
    check(wait(lambda: lst(pE) is False, 20) is True, "(e) Drive shows Grid", lst(pE))
    check(lget(pE, "starsheets_home_list") is None, "(e) the old key is cleared", lget(pE, "starsheets_home_list"))
    pE.reload(); wait(lambda: eng(pE).get("owner") == u3, 60); time.sleep(3)
    check(ask(pE).get("asking") == [] and lst(pE) is False, "(e) after a reload: not asked again, still Grid", [ask(pE), lst(pE)])
    # ---- (f) review r1 M1: asked in step 4 (marker "1"): the Drive row is asked about, nothing cleared first
    u4 = person(s, "f")
    if not check(u4 is not None, "setup: a fresh person for (f)"): sys.exit(3)
    cF0 = new_ctx(s, u4)
    if not check(put(cF0, {"scheme": "light"}) and wait(lambda: sval(cF0, "scheme") == "light", 20) is True, "(f) setup: the account holds a scheme"): sys.exit(3)
    cF = new_ctx(s, u4, {f"starbase.settings.asked.{u4}": "1", "starsheets_home_list": "1"}); pF = open_drive(s, cF, u4)
    check(wait(lambda: (ask(pF).get("asking") or []) == ["drive.view"], 60) is True, "(f) step-4 person: asked about Drive's view only", ask(pF))
    check(lget(pF, "starsheets_home_list") == "1", "(f) the old List key stays while the question waits", lget(pF, "starsheets_home_list"))
    wait_target(pF, "settings_ask:use_account", 20)
    snap(s, pF, f"c142s5-{b}-f-step4-question")
    click_target(pF, "settings_ask:use_account")
    check(wait(lambda: lst(pF) is False, 20) is True, "(f) Use my account's: Drive shows the account's Grid", lst(pF))
    check(lget(pF, "starsheets_home_list") is None, "(f) the old key is cleared after the answer", lget(pF, "starsheets_home_list"))
    mk = lget(pF, f"starbase.settings.asked.{u4}") or ""
    check("drive.view" in mk and "scheme" in mk, "(f) the marker names every row now", mk)
    time.sleep(3)
    check(sval(cF, "drive.view") is None, "(f) nothing sent to the account", server(cF))
    for c in (cA, cB, cC, cD, cE0, cE, cF0, cF): c.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
