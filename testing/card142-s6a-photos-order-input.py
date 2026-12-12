#!/usr/bin/env python3
"""Card 142 step 6a real-browser check: Photos' order (newest or oldest first) follows the person's account.
Real server, real browser; two browser profiles (contexts) for the same person stand for two computers. State is read
from the app's test state (home.photos.newestFirst, settings, settings_ask) and the server's /api/me/settings, never
from page text. What only the browser build runs (helper rule 6, list E): Drive reading the order through the
settings engine (WebStore::setting), reading it again when the account's choices change (Home::logic stamp ->
photos.reread), and the one-time question in the page.
  (a) computer A: the account's order (oldest first, chosen elsewhere) is in use after A reads it; nothing kept in
      this browser's old key
  (b) computer B (a second profile, nothing stored) opens with oldest first, no click
  (c) a person asked in step 5b (marker lists seven rows, no Photos) whose computer holds oldest first (old key,
      account never chose): asked about the order only; real click on "Use my account's": newest first, old key
      cleared, marker names photos.order, nothing sent
  (d) the same with step 4's marker ("1"); and a 5b marker with nothing stored: never asked
  (e) the order clicked while the settings load, and the two-context click by label: proven by the kittests
      s6a_an_order_click_while_the_settings_load_survives and
      s6a_photos_order_follows_the_account_across_two_contexts_by_label (settings_view_tests.rs); the order menu
      itself writes through the same WebStore::set_setting route slice 5's kit clicked for Drive's views.
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s6a-photos-order-input.py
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
def newest(p): return ((state(p).get("home") or {}).get("photos") or {}).get("newestFirst")
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def sval(ctx, name): return ((server(ctx).get(name)) or {}).get("v")
def lget(p, k): return p.evaluate(f"localStorage.getItem('{k}')")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def seed_js(items):
    sets = "".join(f"localStorage.setItem('{k}',{json.dumps(v)});" for k, v in items.items())
    return f"try{{if(!localStorage.getItem('c142s6aseed')){{localStorage.setItem('c142s6aseed','1');{sets}}}}}catch(e){{}}"

def new_ctx(s, user, seed=None):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    if seed: c.add_init_script(seed_js(seed))
    _login(c, s.base, user, "bobpassword1")
    return c

def person(s, tag):
    user = "c142s6a%s%s" % (tag, str(int(time.time()))[-6:])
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

KEY = "starsheets_home_photos_order"
S5B = json.dumps(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope", "compact"])

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    # ---- (a) computer A reads the account's order
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)/(b)"): sys.exit(3)
    cA = new_ctx(s, u1)
    pA = open_page(s, cA, u1)
    if not check(wait(lambda: newest(pA) is True, 30) is True, "(a) setup: newest first (never chosen)", newest(pA)): sys.exit(3)
    if not check(put(cA, {"photos.order": "old"}) and wait(lambda: sval(cA, "photos.order") == "old", 20) is True, "(a) setup: the account holds oldest first"): sys.exit(3)
    pA.reload(); wait(lambda: eng(pA).get("owner") == u1, 60)
    check(wait(lambda: newest(pA) is False, 30) is True, "(a) A uses the account's order: oldest first", newest(pA))
    check(lget(pA, KEY) is None, "(a) nothing kept in this browser's old key", lget(pA, KEY))
    snap(s, pA, f"c142s6a-{b}-a")
    # ---- (b) computer B: same person, a second profile, nothing stored
    cB = new_ctx(s, u1); pB = open_page(s, cB, u1)
    check(wait(lambda: newest(pB) is False, 30) is True, "(b) computer B opens with oldest first, no click", newest(pB))
    check(wait(lambda: ask(pB).get("settled") == u1, 30) is True and ask(pB).get("asking") == [], "(b) nothing stored on B: never asked", ask(pB))
    # ---- (c) asked in step 5b: the order only, and only when this computer holds its own value
    for tag, marker in (("c", S5B), ("d", "1")):
        u = person(s, tag)
        if not check(u is not None, f"setup: a fresh person for ({tag})"): sys.exit(3)
        c0 = new_ctx(s, u)
        if not check(put(c0, {"drive.view": "list"}) and wait(lambda: sval(c0, "drive.view") == "list", 20) is True, f"({tag}) setup: the account holds list"): sys.exit(3)
        c = new_ctx(s, u, {f"starbase.settings.asked.{u}": marker, KEY: "old"}); p = open_page(s, c, u)
        check(wait(lambda: (ask(p).get("asking") or []) == ["photos.order"], 60) is True, f"({tag}) marker {marker[:8]}: asked about the order only", ask(p))
        wait_target(p, "settings_ask:use_account", 20)
        snap(s, p, f"c142s6a-{b}-{tag}-question")
        click_target(p, "settings_ask:use_account")
        check(wait(lambda: ask(p).get("settled") == u, 20) is True, f"({tag}) settled after the answer", ask(p))
        check(wait(lambda: newest(p) is True, 20) is True, f"({tag}) Use my account's: newest first", newest(p))
        check(lget(p, KEY) is None, f"({tag}) the old order key is cleared after the answer", lget(p, KEY))
        check("photos.order" in (lget(p, f"starbase.settings.asked.{u}") or ""), f"({tag}) the marker names photos.order now", lget(p, f"starbase.settings.asked.{u}"))
        time.sleep(3)
        check(sval(c, "photos.order") is None, f"({tag}) Use my account's: nothing sent", server(c))
        if tag == "c":
            c2 = new_ctx(s, u, {f"starbase.settings.asked.{u}": S5B}); p2 = open_page(s, c2, u)
            check(wait(lambda: ask(p2).get("settled") == u, 30) is True and ask(p2).get("asking") == [], "(c) nothing stored here: never asked", ask(p2))
            c2.close()
        c.close(); c0.close()
    for c in (cA, cB): c.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
