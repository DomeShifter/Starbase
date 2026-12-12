#!/usr/bin/env python3
"""Card 142 step 7a real-browser check: Sheets' default formats (Settings > This spreadsheet) follow the person's
account, for NEW sheets only (James, 10 Dec). Real server, real browser; two browser profiles (contexts) for the same
person stand for two computers. State is read from Sheets' test state ("formats": the date/time codes and day-first
reading in use), the server's /api/me/settings and localStorage, never from page text. What only the browser build
runs (helper rule 6, list E): Prefs::load/save through settings_view::formats_text / formats_save, web.rs taking the
account's formats once as the page opens and while Drive shows (settings::follow_account), and the one-time question.
  (a) the account holds US formats (chosen elsewhere): a spreadsheet opened on a computer with nothing stored uses
      them; nothing kept in this browser's old key
  (b) Settings > This spreadsheet, real click on Save: saved through the account, still nothing in the old key
  (c) new sheets only: another computer changes the account to German formats while the sheet is open: the open
      sheet keeps US; a spreadsheet opened afterwards on this computer gets German
  (d) a person asked in step 6a (marker lists eight rows, no formats) whose computer holds its own formats (old
      key: US) while the account holds something else: asked about the formats only; real click on "Use my
      account's": old key cleared, marker names sheets.formats, nothing sent; the same with step 4's marker ("1")
  (e) the early save and the by-label follow: kittests s7a_a_formats_save_while_the_settings_load_survives and
      s7a_formats_follow_the_account_across_two_contexts_by_label (settings_view_tests.rs).
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s7a-formats-input.py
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
def fmt(p): return (state(p).get("formats") or {}).get("date")
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def sval(ctx, name): return ((server(ctx).get(name)) or {}).get("v")
def lget(p, k): return p.evaluate(f"localStorage.getItem('{k}')")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def seed_js(items):
    sets = "".join(f"localStorage.setItem('{k}',{json.dumps(v)});" for k, v in items.items())
    return f"try{{if(!localStorage.getItem('c142s7aseed')){{localStorage.setItem('c142s7aseed','1');{sets}}}}}catch(e){{}}"

def new_ctx(s, user, seed=None):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    if seed: c.add_init_script(seed_js(seed))
    _login(c, s.base, user, "bobpassword1")
    return c

def person(s, tag):
    user = "c142s7a%s%s" % (tag, str(int(time.time()))[-6:])
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers={"Content-Type": "application/json"})
    return user if r.ok else None

def put(ctx, changes):
    t = int(time.time() * 1000)
    r = ctx.request.post(BASE + "/api/me/settings", data=json.dumps({"changes": {k: {"v": v, "t": t} for k, v in changes.items()}}), headers={"Content-Type": "application/json"})
    return r.ok

def new_sheet(ctx, tag):
    r = ctx.request.post(BASE + "/api/new?kind=sheet&name=c142s7a-%s-%s-%d&folder=&token=c142s7a%s%d" % (tag, b, int(time.time()), tag, int(time.time() * 1000)))
    return r.json().get("id") if r.status == 201 else None

def open_page(s, ctx, user, path="/?test"):
    p = ctx.new_page(); s.goto(path, page=p)
    ok = wait(lambda: eng(p).get("owner") == user, 60) is True
    if not check(ok, f"setup: the engine knows {user} on {path}", eng(p)): sys.exit(3)
    return p

KEY = "starsheets_settings"
US = {"locale": 1, "date": "m/d/yyyy", "time": "h:mm:ss AM/PM", "number": "", "separators": 0, "toolbar": None}
DE = {"locale": 5, "date": "dd.mm.yyyy", "time": "hh:mm:ss", "number": "", "separators": 1, "toolbar": None}
S6A = json.dumps(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope", "compact", "photos.order"])

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    # ---- (a) the account's formats on a computer with nothing stored
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)-(c)"): sys.exit(3)
    cA = new_ctx(s, u1)
    if not check(put(cA, {"sheets.formats": US}) and wait(lambda: sval(cA, "sheets.formats") == US, 20) is True, "(a) setup: the account holds US formats"): sys.exit(3)
    f1 = new_sheet(cA, "one")
    if not check(f1 is not None, "(a) setup: a spreadsheet of the person's own"): sys.exit(3)
    pA = open_page(s, cA, u1, "/?file=%s&test" % f1)
    check(wait(lambda: fmt(pA) == "m/d/yyyy", 30) is True, "(a) the spreadsheet uses the account's US dates", state(pA).get("formats"))
    check(lget(pA, KEY) is None, "(a) nothing kept in this browser's old key", lget(pA, KEY))
    snap(s, pA, f"c142s7a-{b}-a-sheet")
    # ---- (b) Settings > This spreadsheet, Save: through the account
    click_target(pA, "account:avatar", button=3)
    if not check(bool(wait_target(pA, "settings:tab:This spreadsheet", 20)), "(b) setup: Settings open with This spreadsheet"): sys.exit(3)
    click_target(pA, "settings:tab:This spreadsheet")
    if not check(bool(wait_target(pA, "settings:save", 20)), "(b) setup: Save shows"): sys.exit(3)
    snap(s, pA, f"c142s7a-{b}-b-settings")
    click_target(pA, "settings:save")
    time.sleep(3)
    check(lget(pA, KEY) is None, "(b) Save kept nothing in this browser's old key", lget(pA, KEY))
    check(sval(cA, "sheets.formats") == US and fmt(pA) == "m/d/yyyy", "(b) the account and the sheet still hold US", (sval(cA, "sheets.formats"), fmt(pA)))
    # ---- (c) new sheets only
    cB = new_ctx(s, u1)
    if not check(put(cB, {"sheets.formats": DE}) and wait(lambda: sval(cB, "sheets.formats") == DE, 20) is True, "(c) setup: another computer chooses German formats"): sys.exit(3)
    pA.evaluate("window.dispatchEvent(new Event('focus'))")
    time.sleep(5)
    check(fmt(pA) == "m/d/yyyy", "(c) the open spreadsheet keeps its US dates", state(pA).get("formats"))
    f2 = new_sheet(cA, "two")
    pA2 = open_page(s, cA, u1, "/?file=%s&test" % f2)
    check(wait(lambda: fmt(pA2) == "dd.mm.yyyy", 30) is True, "(c) a spreadsheet opened afterwards gets German dates", state(pA2).get("formats"))
    snap(s, pA2, f"c142s7a-{b}-c-new-sheet")
    for c in (cA, cB): c.close()
    # ---- (d) asked in step 6a / step 4: formats only, only when this computer holds its own value
    for tag, marker in (("d", S6A), ("e", "1")):
        u = person(s, tag)
        if not check(u is not None, f"setup: a fresh person for ({tag})"): sys.exit(3)
        c0 = new_ctx(s, u)
        if not check(put(c0, {"drive.view": "list"}) and wait(lambda: sval(c0, "drive.view") == "list", 20) is True, f"({tag}) setup: the account holds list"): sys.exit(3)
        c = new_ctx(s, u, {f"starbase.settings.asked.{u}": marker, KEY: json.dumps(US)}); p = open_page(s, c, u)
        want = ["sheets.formats"] if marker != "1" else None
        got = wait(lambda: ask(p).get("asking") or None, 60) or []
        check("sheets.formats" in got and (want is None or got == want), f"({tag}) marker {marker[:8]}: asked about the formats" + (" only" if want else ""), ask(p))
        wait_target(p, "settings_ask:use_account", 20)
        snap(s, p, f"c142s7a-{b}-{tag}-question")
        click_target(p, "settings_ask:use_account")
        check(wait(lambda: ask(p).get("settled") == u, 20) is True, f"({tag}) settled after the answer", ask(p))
        check(wait(lambda: lget(p, KEY) is None, 10) is True, f"({tag}) the old formats key is cleared after the answer", lget(p, KEY))
        check('"sheets.formats"' in (lget(p, f"starbase.settings.asked.{u}") or ""), f"({tag}) the marker names sheets.formats now", lget(p, f"starbase.settings.asked.{u}"))
        time.sleep(3)
        check(sval(c, "sheets.formats") is None, f"({tag}) Use my account's: nothing sent", server(c))
        c.close(); c0.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
