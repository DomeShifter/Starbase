#!/usr/bin/env python3
"""Card 142 step 6b real-browser check: spelling (on/off, UK or US English, Docs' grammar) follows the person's
account, one choice for Sheets, Docs and Slides. Real server, real browser; two browser profiles (contexts) for the
same person stand for two computers. State is read from each app's test state (Sheets spell, Docs spell/grammar,
Slides spelling.started), the server's /api/me/settings and localStorage, never from page text. What only the browser
build runs (helper rule 6, list E): each app's web.rs reading the choice through the settings engine
(settings_view::spell_read / spell_text), Slides waiting for the account before starting its checker, Sheets'
Spelling tab saving through spell_save, and the one-time question in the page.
  (a) the account holds off, US English, grammar off (chosen elsewhere): on a computer with nothing stored Sheets,
      Docs and Slides all use it after they read it; nothing kept in this browser's old key
  (b) a spreadsheet's Settings, Spelling section, real click on "Check spelling while typing" (on again): the server holds on; a second
      profile's Docs opens with spelling on, no click
  (c) a person asked in step 6a (marker lists eight rows, no spelling) whose computer holds its own spelling (old
      key: off) while the account holds something else: asked about spelling only; real click on "Use my account's":
      the account's in use, old key cleared, marker names spell, nothing sent
  (d) the same with step 4's marker ("1"); and a 6a marker with nothing stored: never asked
  (e) the early click and the by-label follow in all three apps: kittests s6b_a_spelling_click_while_the_settings_
      load_survives and s6b_spelling_follows_the_account_in_sheets_docs_and_slides_by_label (settings_view_tests.rs).
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s6b-spelling-input.py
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
def sheets_spell(p):
    sp = state(p).get("spell") or {}
    return (sp.get("on"), sp.get("lang"))
def docs_spell(p):
    st = state(p); sp = st.get("spell") or {}
    return (sp.get("proofing"), sp.get("defaultLanguage"))
def slides_started(p): return (state(p).get("spelling") or {}).get("started")
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def sval(ctx, name): return ((server(ctx).get(name)) or {}).get("v")
def lget(p, k): return p.evaluate(f"localStorage.getItem('{k}')")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def seed_js(items):
    sets = "".join(f"localStorage.setItem('{k}',{json.dumps(v)});" for k, v in items.items())
    return f"try{{if(!localStorage.getItem('c142s6bseed')){{localStorage.setItem('c142s6bseed','1');{sets}}}}}catch(e){{}}"

def new_ctx(s, user, seed=None):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    if seed: c.add_init_script(seed_js(seed))
    _login(c, s.base, user, "bobpassword1")
    return c

def person(s, tag):
    user = "c142s6b%s%s" % (tag, str(int(time.time()))[-6:])
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers={"Content-Type": "application/json"})
    return user if r.ok else None

def put(ctx, changes):
    t = int(time.time() * 1000)
    r = ctx.request.post(BASE + "/api/me/settings", data=json.dumps({"changes": {k: {"v": v, "t": t} for k, v in changes.items()}}), headers={"Content-Type": "application/json"})
    return r.ok

def open_page(s, ctx, user, path="/?test", must=True):
    p = ctx.new_page(); s.goto(path, page=p)
    ok = wait(lambda: eng(p).get("owner") == user, 60) is True
    if must and not check(ok, f"setup: the engine knows {user} on {path}", eng(p)): sys.exit(3)
    return p

KEY = "starsheets.spell"
OFF_US = {"on": False, "lang": "en-US", "grammar": False}
S6A = json.dumps(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope", "compact", "photos.order"])

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    # ---- (a) the account's choice in all three apps on a computer with nothing stored
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)/(b)"): sys.exit(3)
    cA = new_ctx(s, u1)
    if not check(put(cA, {"spell": OFF_US}) and wait(lambda: sval(cA, "spell") == OFF_US, 20) is True, "(a) setup: the account holds off, US English, grammar off"): sys.exit(3)
    r = cA.request.post(BASE + "/api/new?kind=sheet&name=c142s6b-sheet-%s-%d&folder=&token=c142s6b%d" % (b, int(time.time()), int(time.time() * 1000)))
    fid = r.json().get("id") if r.status == 201 else None
    if not check(fid is not None, "(a) setup: a spreadsheet of the person's own", r.status): sys.exit(3)
    pA = open_page(s, cA, u1, "/?file=%s&test" % fid)
    check(wait(lambda: sheets_spell(pA) == (False, "en-US"), 30) is True, "(a) Sheets: off, US English", sheets_spell(pA))
    check(lget(pA, KEY) is None, "(a) nothing kept in this browser's old key", lget(pA, KEY))
    snap(s, pA, f"c142s6b-{b}-a-sheets")
    pD = open_page(s, cA, u1, "/docs/?test")
    check(wait(lambda: docs_spell(pD) == (False, "en-US"), 30) is True, "(a) Docs: proofing off, new documents in US English", docs_spell(pD))
    check(wait(lambda: (state(pD).get("grammar") or {}).get("on") is not True, 10) is True, "(a) Docs: grammar not on", state(pD).get("grammar"))
    pD.close()
    r = cA.request.post(BASE + "/api/new?kind=slides&name=c142s6b-deck-%s-%d&folder=&token=c142s6bd%d" % (b, int(time.time()), int(time.time() * 1000)))
    did = r.json().get("id") if r.status == 201 else None
    if not check(did is not None, "(a) setup: a deck of the person's own", r.status): sys.exit(3)
    pS = open_page(s, cA, u1, "/slides/?file=%s&test" % did)
    check(wait(lambda: slides_started(pS) == {"on": False, "lang": "en-US"}, 30) is True, "(a) Slides: started off, US English", slides_started(pS))
    snap(s, pS, f"c142s6b-{b}-a-slides")
    pS.close()
    # ---- (b) Sheets' Spelling tab click goes to the account; computer B's Docs follows
    click_target(pA, "account:avatar", button=3)
    if not check(bool(wait_target(pA, "settings:tab:This spreadsheet", 20)), "(b) setup: Settings open with This spreadsheet"): sys.exit(3)
    click_target(pA, "settings:tab:This spreadsheet")
    click_target(pA, "settings:section:spelling")
    if not check(bool(wait_target(pA, "spell:on", 20)), "(b) setup: the Spelling section shows"): sys.exit(3)
    snap(s, pA, f"c142s6b-{b}-b-tab")
    click_target(pA, "spell:on")
    check(wait(lambda: (sval(cA, "spell") or {}).get("on") is True, 20) is True, "(b) the click is saved to the account: on", sval(cA, "spell"))
    check(lget(pA, KEY) is None, "(b) nothing kept in this browser's old key", lget(pA, KEY))
    cB = new_ctx(s, u1); pB = open_page(s, cB, u1, "/docs/?test")
    check(wait(lambda: docs_spell(pB) == (True, "en-US"), 30) is True, "(b) computer B's Docs: spelling on, US English, no click", docs_spell(pB))
    snap(s, pB, f"c142s6b-{b}-b-docs")
    # ---- (c)/(d) asked in step 6a / step 4: spelling only, and only when this computer holds its own value
    for tag, marker in (("c", S6A), ("d", "1")):
        u = person(s, tag)
        if not check(u is not None, f"setup: a fresh person for ({tag})"): sys.exit(3)
        c0 = new_ctx(s, u)
        if not check(put(c0, {"drive.view": "list"}) and wait(lambda: sval(c0, "drive.view") == "list", 20) is True, f"({tag}) setup: the account holds list"): sys.exit(3)
        c = new_ctx(s, u, {f"starbase.settings.asked.{u}": marker, KEY: json.dumps(OFF_US)}); p = open_page(s, c, u)
        check(wait(lambda: (ask(p).get("asking") or []) == ["spell"], 60) is True, f"({tag}) marker {marker[:8]}: asked about spelling only", ask(p))
        wait_target(p, "settings_ask:use_account", 20)
        snap(s, p, f"c142s6b-{b}-{tag}-question")
        click_target(p, "settings_ask:use_account")
        check(wait(lambda: ask(p).get("settled") == u, 20) is True, f"({tag}) settled after the answer", ask(p))
        pd = open_page(s, c, u, "/docs/?test")
        check(wait(lambda: docs_spell(pd) == (True, "en-GB"), 30) is True, f"({tag}) Use my account's: Docs on, British English", docs_spell(pd))
        check(lget(p, KEY) is None, f"({tag}) the old spelling key is cleared after the answer", lget(p, KEY))
        check('"spell"' in (lget(p, f"starbase.settings.asked.{u}") or ""), f"({tag}) the marker names spell now", lget(p, f"starbase.settings.asked.{u}"))
        time.sleep(3)
        check(sval(c, "spell") is None, f"({tag}) Use my account's: nothing sent", server(c))
        if tag == "c":
            c2 = new_ctx(s, u, {f"starbase.settings.asked.{u}": S6A}); p2 = open_page(s, c2, u)
            check(wait(lambda: ask(p2).get("settled") == u, 30) is True and ask(p2).get("asking") == [], "(c) nothing stored here: never asked", ask(p2))
            c2.close()
        c.close(); c0.close()
    for c in (cA, cB): c.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
