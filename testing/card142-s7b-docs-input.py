#!/usr/bin/env python3
"""Card 142 step 7b real-browser check: Docs' default styles, Synonyms on double-click and the View switches (details
bar, pages side by side, comments) follow the person's account. Real server, real browser; two browser profiles
(contexts) for the same person stand for two computers. State is read from Docs' test state (shell.wordCountShown,
pagesSideBySide, commentsMode, dirty, text), the server's /api/me/settings and localStorage, never from page text.
What only the browser build runs (helper rule 6, list E): Flags::sync / synonyms / mystyles through settings_view
read/write on the real engine, the focus catch-up, and the one-time question in Drive.
  (a) the account holds View switches and synonyms off (chosen elsewhere): Docs on a computer with nothing stored uses
      them; nothing kept in this browser's old keys
  (b) real mouse clicks on View > Show details bar: saved to the account, still nothing in the old key
  (c) another computer changes the View switches and saves default styles while a document is open: the view
      follows after focus; the open document's words are unchanged and it is not marked unsaved (styles: new
      documents only, kittest s7b_my_default_styles_arriving_never_change_the_open_document)
  (d) a person asked in step 7a (marker without Docs rows) / step 4 ("1") whose computer holds Synonyms off (old key)
      while the account holds something else: asked about synonyms only; real click on "Use my account's": old key
      cleared, marker names docs.synonyms_off, nothing sent
  (e) the early click and the by-label follow: kittests s7b_docs_clicks_while_the_settings_load_survive_and_are_never_
      another_persons and s7b_*_across_two_contexts_by_label (settings_view_docs_tests.rs).
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s7b-docs-input.py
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

H = "(window.starsheets||window.stardocs)"
def state(p):
    p.wait_for_function(f"!!{H}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.state())")).get("ok") or {}
def eng(p): return state(p).get("settings") or {}
def ask(p): return state(p).get("settings_ask") or {}
def view(p):
    sh = state(p).get("shell") or {}
    return (sh.get("wordCountShown"), sh.get("pagesSideBySide"), sh.get("commentsMode"))
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def sval(ctx, name): return ((server(ctx).get(name)) or {}).get("v")
def lget(p, k): return p.evaluate(f"localStorage.getItem('{k}')")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def docs_click(p, name, secs=20):
    """A real mouse click on a Docs target (window.stardocs targets: menu titles 'menu:View', items by label)."""
    xy = wait(lambda: (state(p).get("targets") or {}).get(name), secs)
    if not check(bool(xy), f"setup: Docs shows {name}", list((state(p).get("targets") or {}).keys())[:20]): sys.exit(3)
    p.mouse.click(xy[0], xy[1]); time.sleep(0.8)

def seed_js(items):
    sets = "".join(f"localStorage.setItem('{k}',{json.dumps(v)});" for k, v in items.items())
    return f"try{{if(!localStorage.getItem('c142s7bseed')){{localStorage.setItem('c142s7bseed','1');{sets}}}}}catch(e){{}}"

def new_ctx(s, user, seed=None):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    if seed: c.add_init_script(seed_js(seed))
    _login(c, s.base, user, "bobpassword1")
    return c

def person(s, tag):
    user = "c142s7b%s%s" % (tag, str(int(time.time()))[-6:])
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers={"Content-Type": "application/json"})
    return user if r.ok else None

def refocus(p):
    p.evaluate("""() => { window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange'));
        window.__sbf = document.activeElement; if (window.__sbf && window.__sbf.blur) window.__sbf.blur();
        const c = document.querySelector('canvas'); if (c) c.blur(); }""")
    time.sleep(1.5)
    p.evaluate("""() => { window.dispatchEvent(new Event('focus'));
        const c = window.__sbf || document.querySelector('canvas'); if (c && c.focus) c.focus(); }""")
    p.bring_to_front()

def put(ctx, changes):
    t = int(time.time() * 1000)
    r = ctx.request.post(BASE + "/api/me/settings", data=json.dumps({"changes": {k: {"v": v, "t": t} for k, v in changes.items()}}), headers={"Content-Type": "application/json"})
    return r.ok

def new_doc(ctx, tag):
    r = ctx.request.post(BASE + "/api/new?kind=doc&name=c142s7b-%s-%s-%d&folder=&token=c142s7b%s%d" % (tag, b, int(time.time()), tag, int(time.time() * 1000)))
    return r.json().get("id") if r.status == 201 else None

def open_page(s, ctx, user, path):
    p = ctx.new_page(); s.goto(path, page=p)
    ok = wait(lambda: eng(p).get("owner") == user, 60) is True
    if not check(ok, f"setup: the engine knows {user} on {path}", eng(p)): sys.exit(3)
    return p

FLAGS, SYN = "stardocs.flags", "stardocs.synonyms"
STYLES = [{"id": "Normal", "name": "Normal", "kind": "Paragraph", "para": {}, "chr": {"font": "Georgia", "size": 14.0}, "quick": True, "hidden": False, "builtin": True}]
S7A = json.dumps(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope", "compact", "photos.order", "spell", "sheets.formats"])

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    # ---- (a) the account's switches on a computer with nothing stored
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)-(c)"): sys.exit(3)
    cA = new_ctx(s, u1)
    if not check(put(cA, {"docs.flags": "pages2,commentsHide", "docs.synonyms_off": True}) and wait(lambda: sval(cA, "docs.flags") == "pages2,commentsHide", 20) is True, "(a) setup: the account holds the switches"): sys.exit(3)
    f1 = new_doc(cA, "one")
    if not check(f1 is not None, "(a) setup: a document of the person's own"): sys.exit(3)
    pA = open_page(s, cA, u1, "/docs/?file=%s&test" % f1)
    check(wait(lambda: view(pA) == (False, "pages2", "commentsHide"), 30) is True, "(a) Docs: details bar hidden, 2 pages, comments hidden", view(pA))
    check(lget(pA, FLAGS) is None and lget(pA, SYN) is None, "(a) nothing kept in this browser's old keys", (lget(pA, FLAGS), lget(pA, SYN)))
    snap(s, pA, f"c142s7b-{b}-a-docs")
    # ---- (b) View > Show details bar, real clicks: to the account
    docs_click(pA, "menu:View")
    docs_click(pA, "Show details bar")
    check(wait(lambda: sval(cA, "docs.flags") == "words,pages2,commentsHide", 20) is True, "(b) the click is saved to the account", sval(cA, "docs.flags"))
    check(view(pA)[0] is True and lget(pA, FLAGS) is None, "(b) details bar shown, nothing in the old key", (view(pA), lget(pA, FLAGS)))
    p_keys = pA.keyboard; p_keys.press("Escape")
    # ---- (c) another computer changes them while the document is open
    st = state(pA); before = (st.get("text"), st.get("dirty"))
    cB = new_ctx(s, u1)
    if not check(put(cB, {"docs.flags": "pages1", "docs.my_styles": STYLES}) and wait(lambda: sval(cB, "docs.flags") == "pages1", 20) is True, "(c) setup: another computer chooses 1 page and saves default styles"): sys.exit(3)
    refocus(pA)
    check(wait(lambda: view(pA) == (False, "pages1", "commentsExpand"), 30) is True, "(c) the open page follows: 1 page", view(pA))
    st = state(pA)
    check((st.get("text"), st.get("dirty")) == before and before[1] is False, "(c) the open document's words unchanged, not marked unsaved", (st.get("text"), st.get("dirty")))
    snap(s, pA, f"c142s7b-{b}-c-follow")
    for c in (cA, cB): c.close()
    # ---- (d) asked in step 7a / step 4: synonyms only, only when this computer holds its own value
    for tag, marker in (("d", S7A), ("e", "1")):
        u = person(s, tag)
        if not check(u is not None, f"setup: a fresh person for ({tag})"): sys.exit(3)
        c0 = new_ctx(s, u)
        if not check(put(c0, {"drive.view": "list"}) and wait(lambda: sval(c0, "drive.view") == "list", 20) is True, f"({tag}) setup: the account holds list"): sys.exit(3)
        c = new_ctx(s, u, {f"starbase.settings.asked.{u}": marker, SYN: "off"}); p = open_page(s, c, u, "/?test")
        want = ["docs.synonyms_off"] if marker != "1" else None
        got = wait(lambda: ask(p).get("asking") or None, 60) or []
        check("docs.synonyms_off" in got and (want is None or got == want), f"({tag}) marker {marker[:8]}: asked about synonyms" + (" only" if want else ""), ask(p))
        wait_target(p, "settings_ask:use_account", 20)
        snap(s, p, f"c142s7b-{b}-{tag}-question")
        click_target(p, "settings_ask:use_account")
        check(wait(lambda: ask(p).get("settled") == u, 20) is True, f"({tag}) settled after the answer", ask(p))
        check(wait(lambda: lget(p, SYN) is None, 10) is True, f"({tag}) the old synonyms key is cleared after the answer", lget(p, SYN))
        check('"docs.synonyms_off"' in (lget(p, f"starbase.settings.asked.{u}") or ""), f"({tag}) the marker names docs.synonyms_off now", lget(p, f"starbase.settings.asked.{u}"))
        time.sleep(3)
        check(sval(c, "docs.synonyms_off") is None, f"({tag}) Use my account's: nothing sent", server(c))
        c.close(); c0.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
