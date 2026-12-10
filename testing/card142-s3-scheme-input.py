#!/usr/bin/env python3
"""Card 142 step 3a real-browser check: the colour scheme is saved to the account through the shared settings engine
and followed by the other apps. Real server, real browser, real clicks on house::target names:
  (a) Drive, Settings, Appearance: choose Dark and Save; GET /api/me/settings has scheme=dark
  (b) a second browser context, same person, Docs open: after focus Docs is dark (state theme.interface)
  (d) a third context, same person, a spreadsheet open: after focus Sheets is dark (settings state + page luminance)
  (c) Bob signed in in another context with Docs open: no change for him (still light, nothing saved for him)
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s3-scheme-input.py
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, sys, time
from starbase_browser import session, _store_js, _login, chrome_luminance, DARK_MAX, LIGHT_MIN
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
def choose(p, name, value):
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.run('settings:set',{json.dumps({'name': name, 'value': value})}))"))
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def entry(area, name): return (area.get(name) or {}).get("v")
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)
def docs_scheme(p): return (state(p).get("theme") or {}).get("interface")
def lum(p): return chrome_luminance(p)

def new_ctx(s, user, pw, local=None):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    if local is not None: c.add_init_script(_store_js(local))
    _login(c, s.base, user, pw)
    return c

def refocus(p):
    p.evaluate("""() => { window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange'));
        window.__sbf = document.activeElement; if (window.__sbf && window.__sbf.blur) window.__sbf.blur();
        const c = document.querySelector('canvas'); if (c) c.blur(); }""")
    time.sleep(1.5)
    p.evaluate("""() => { window.dispatchEvent(new Event('focus'));
        const c = window.__sbf || document.querySelector('canvas'); if (c && c.focus) c.focus(); }""")
    p.bring_to_front()

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base; J = {"Content-Type": "application/json"}
    # Drive as ada, light local copy: a dark page can only come from the account.
    c1 = new_ctx(s, "ada", "adapassword", local=False); p1 = c1.new_page(); s.goto("/?test", page=p1)
    if not check(bool(wait(lambda: eng(p1).get("owner") == "ada", 60)), "drive: the engine learns the signed-in person (ada)", eng(p1)): sys.exit(3)
    choose(p1, "scheme", "light")
    if not check(wait(lambda: entry(server(c1), "scheme") == "light", 20) is True, "start: the account holds Light", server(c1)): sys.exit(3)
    # The other contexts open while the account says Light.
    c2 = new_ctx(s, "ada", "adapassword", local=False); p2 = c2.new_page(); s.goto("/docs/?test", page=p2)
    r = c2.request.post(BASE + "/api/new?kind=sheet&name=c142s3-sheet-%s-%d&folder=&token=c142s3%d" % (b, int(time.time()), int(time.time() * 1000)))
    fid = r.json().get("id") if r.status == 201 else None
    if not check(fid is not None, "setup: a spreadsheet for ada", r.status): sys.exit(3)
    c3 = new_ctx(s, "ada", "adapassword", local=False); p3 = c3.new_page(); s.goto("/?file=%s&test" % fid, page=p3)
    user = "bob" + str(int(time.time()))[-6:]
    s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "Bob", "password": "bobpassword1"}), headers=J)
    c4 = new_ctx(s, user, "bobpassword1"); p4 = c4.new_page(); s.goto("/docs/?test", page=p4)
    ready = [wait(lambda p=p: eng(p).get("owner"), 60) for p in (p2, p3, p4)]
    if not check(ready == ["ada", "ada", user], "setup: Docs, Sheets (ada) and Docs (bob) know who is signed in", ready): sys.exit(3)
    time.sleep(2)
    check(docs_scheme(p2) == "light", "docs (ada): light before the choice", docs_scheme(p2))
    check(lum(p3) >= LIGHT_MIN, "sheets (ada): light before the choice", lum(p3))
    check(docs_scheme(p4) == "light", "docs (bob): light before the choice", docs_scheme(p4))
    # (a) real clicks in Drive: avatar menu, Settings opens on Appearance, Dark, Save
    p1.bring_to_front(); snap(s, p1, f"c142s3-{b}-drive-start")
    click_target(p1, "account:avatar", button=3)
    wait_target(p1, "appearance:now", 20)
    click_target(p1, "appearance:scheme:dark")
    time.sleep(0.8); snap(s, p1, f"c142s3-{b}-drive-dark-picked")
    click_target(p1, "settings:save")
    check(wait(lambda: entry(server(c1), "scheme") == "dark", 20) is True, "(a) after Save the server has scheme=dark (GET /api/me/settings)", server(c1))
    check(wait(lambda: eng(p1).get("pending") == [], 20) is True, "(a) nothing left waiting to be saved", eng(p1))
    sc1 = ((state(p1).get("account") or {}).get("scheme")) or {}
    check(sc1.get("choice") == "dark" and sc1.get("dark") is True, "(a) Drive itself shows dark", sc1)
    # (b) Docs, same person, other context
    for _ in range(4):
        refocus(p2)
        if wait(lambda: docs_scheme(p2) == "dark", 8): break
    check(docs_scheme(p2) == "dark", "(b) second context: Docs is dark after focus", [docs_scheme(p2), eng(p2), p2.evaluate("localStorage.getItem('starbase.scheme')")]); snap(s, p2, f"c142s3-{b}-docs-dark")
    # (d) Sheets
    for _ in range(4):
        refocus(p3)
        if wait(lambda: eng(p3).get("values", {}).get("scheme") == "dark", 8): break
    time.sleep(2)
    check(eng(p3).get("values", {}).get("scheme") == "dark", "(d) Sheets has the account's scheme (dark)", eng(p3))
    check(wait(lambda: lum(p3) <= DARK_MAX, 15) is True, "(d) Sheets frame is dark (luminance)", lum(p3)); snap(s, p3, f"c142s3-{b}-sheets-dark")
    # (c) Bob: no change
    for _ in range(3):
        refocus(p4); time.sleep(3)
    check(docs_scheme(p4) == "light", "(c) bob's Docs stays light", docs_scheme(p4))
    check(entry(eng(p4).get("values") or {}, "scheme") in (None, "system", "light") and (eng(p4).get("values") or {}).get("scheme") != "dark", "(c) bob's settings state does not hold dark", eng(p4))
    check(entry(server(c4), "scheme") != "dark", "(c) the server holds no dark for bob", server(c4)); snap(s, p4, f"c142s3-{b}-bob-docs")
    # leave ada on Light for the next run
    choose(p1, "scheme", "light"); wait(lambda: entry(server(c1), "scheme") == "light", 20)
    for c in (c1, c2, c3, c4): c.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
