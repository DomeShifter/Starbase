#!/usr/bin/env python3
"""Card 142 step 2 real-browser check of the shared settings engine (no setting is read through it yet, so this
drives the engine through the test hook: window.starsheets / window.stardocs `settings:set`, and the `settings`
field of state()). Real server, real browser:
  (a) Sheets, ada chooses a setting; after the short pause GET /api/me/settings has it; the local copy is stamped ada
  (b) a second ada context saves another value; on focus the first context catches up
  (c) Sign out through the account menu: the local copy is gone
  (d) the same as (a) in Docs
  (e) review M1: tab 1 as ada chooses while the server is unreachable, ada signs out and bob signs in (same browser),
      the server comes back, tab 1 gets focus: bob's settings do NOT hold ada's choice
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s2-settings-engine-input.py
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, sys, time
from starbase_browser import session, _store_js, _login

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

def hook(p): return "(window.starsheets||window.stardocs)"
def state(p):
    h = hook(p)
    p.wait_for_function(f"!!{h}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {h}.wait({h}.state())")).get("ok") or {}
def eng(p): return state(p).get("settings") or {}
def choose(p, name, value):
    h = hook(p)
    return json.loads(p.evaluate(f"async () => await {h}.wait({h}.run('settings:set',{json.dumps({'name': name, 'value': value})}))"))
def cached(p):
    t = p.evaluate("localStorage.getItem('starbase.settings')")
    return json.loads(t) if t else None
def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def entry(area, name): return (area.get(name) or {}).get("v")
def targets(p): return state(p).get("targets") or {}
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def new_ada(s):
    c = s.browser.new_context(viewport={"width": 1300, "height": 900})
    c.add_init_script(_store_js(True)); _login(c, s.base, "ada", "adapassword")
    return c

def refocus(p):
    """Lose focus, then get it back, as switching windows does."""
    p.evaluate("""() => { window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange'));
        const c = document.querySelector('canvas'); if (c) c.blur(); }""")
    time.sleep(1.5)
    p.evaluate("""() => { window.dispatchEvent(new Event('focus'));
        const c = document.querySelector('canvas'); if (c) c.focus(); }""")
    p.bring_to_front()

b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    c1 = new_ada(s); p1 = c1.new_page(); s.goto("/?test", page=p1)
    # Owner known (first answer from /api/info) before anything is chosen.
    ready = wait(lambda: eng(p1).get("owner") == "ada", 60)
    snap(s, p1, f"c142s2-{b}-sheets-start")
    if not check(bool(ready), "sheets: the engine learns the signed-in person (ada)", eng(p1)): sys.exit(3)
    start = entry(server(c1), "scheme")
    first, second = [v for v in ("dark", "light", "system") if v != start][:2]
    # (a)
    r = choose(p1, "scheme", first)
    check("ok" in r, "sheets: choosing a setting through the engine is accepted", r)
    check(eng(p1).get("values", {}).get("scheme") == first, f"sheets: used at once ({first})", eng(p1))
    check(wait(lambda: entry(server(c1), "scheme") == first, 20) is True, "sheets: after the short pause the server has it (GET /api/me/settings)", server(c1))
    check(wait(lambda: eng(p1).get("pending") == [], 20) is True, "sheets: nothing left waiting to be saved", eng(p1))
    ls = cached(p1) or {}
    check(ls.get("owner") == "ada" and entry(ls.get("known") or {}, "scheme") == first, "sheets: the local copy in this browser is stamped ada and holds the saved value", ls)
    # (b)
    c2 = new_ada(s); p2 = c2.new_page(); s.goto("/?test", page=p2)
    check(wait(lambda: eng(p2).get("values", {}).get("scheme") == first, 30) is True, "second context: starts with the server's value", eng(p2))
    time.sleep(1.2)  # a later stamp than the first save
    choose(p2, "scheme", second)
    check(wait(lambda: entry(server(c2), "scheme") == second, 20) is True, "second context: its different value reaches the server", server(c2))
    check(eng(p1).get("values", {}).get("scheme") == first, "first context: not changed yet (no focus change)", eng(p1))
    for _ in range(4):
        refocus(p1)
        if wait(lambda: eng(p1).get("values", {}).get("scheme") == second, 8): break
    check(eng(p1).get("values", {}).get("scheme") == second, f"first context: on focus it caught up ({second})", eng(p1))
    check(entry((cached(p1) or {}).get("known") or {}, "scheme") == second, "first context: the local copy changed too", cached(p1))
    snap(s, p1, f"c142s2-{b}-sheets-caught-up")
    c2.close()
    # (c) sign out through the account menu (real clicks)
    def click(name):
        tg = wait(lambda: targets(p1).get(name), 30)
        if not tg: return False
        p1.mouse.move(*tg[:2]); time.sleep(0.3); p1.mouse.click(*tg[:2]); time.sleep(1); return True
    check(cached(p1) is not None, "sheets: a local copy exists before sign-out", cached(p1))
    ok = click("account:avatar") and click("account:row:signout")
    check(ok, "sheets: Sign out clicked through the account menu")
    gone = wait(lambda: p1.evaluate("localStorage.getItem('starbase.settings')") is None, 30)
    check(bool(gone), "sheets: after sign-out the local copy is gone", p1.evaluate("localStorage.getItem('starbase.settings')"))
    snap(s, p1, f"c142s2-{b}-signed-out")
    c1.close()
    # (d) Docs
    c3 = new_ada(s); p3 = c3.new_page(); s.goto("/docs/?test", page=p3)
    ready = wait(lambda: eng(p3).get("owner") == "ada", 60)
    snap(s, p3, f"c142s2-{b}-docs-start")
    if not check(bool(ready), "docs: the engine learns the signed-in person (ada)", eng(p3)): sys.exit(3)
    cur = entry(server(c3), "scheme")
    val = "light" if cur == "dark" else "dark"
    r = choose(p3, "scheme", val)
    check("ok" in r, "docs: choosing a setting through the engine is accepted", r)
    check(wait(lambda: entry(server(c3), "scheme") == val, 20) is True, "docs: after the short pause the server has it", server(c3))
    ls = cached(p3) or {}
    check(ls.get("owner") == "ada" and entry(ls.get("known") or {}, "scheme") == val, "docs: the local copy is stamped ada and holds the saved value", ls)
    c3.close()
    # (e) a tab left open across a sign-out and another person's sign-in
    J = {"Content-Type": "application/json"}
    owner = s.owner_ctx()
    user = "bob" + str(int(time.time()))[-6:]
    owner.request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "Bob", "password": "bobpassword1"}), headers=J)
    c4 = new_ada(s); p4 = c4.new_page(); s.goto("/?test", page=p4)
    if not check(bool(wait(lambda: eng(p4).get("owner") == "ada", 60)), "tab 1: the engine learns ada", eng(p4)): sys.exit(3)
    p4.route("**/api/me/settings", lambda r: r.abort())
    cur = (eng(p4).get("values") or {}).get("compact")
    r = choose(p4, "compact", not bool(cur))
    check("ok" in r, "tab 1: ada chooses while the server cannot be reached", r)
    time.sleep(3)
    check(eng(p4).get("pending") == ["compact"], "tab 1: the choice stays pending (nothing could be saved)", eng(p4))
    # tab 2 (same browser, same cookies): ada signs out, bob signs in
    out = c4.request.post(BASE + "/api/logout", data="{}", headers=J)
    check(out.ok, "tab 2: ada signs out", out.status)
    _login(c4, BASE, user, "bobpassword1")
    who = c4.request.get(BASE + "/api/info").json().get("user", {}).get("username")
    check(who == user, "tab 2: bob is signed in", who)
    p4.unroute("**/api/me/settings")
    for _ in range(4):
        refocus(p4)
        time.sleep(3)
    bob_now = server(c4)
    snap(s, p4, f"c142s2-{b}-other-person")
    check(c4.request.get(BASE + "/api/me/settings").ok, "bob's settings can be read")
    check("compact" not in bob_now, "bob's settings do NOT contain ada's choice", bob_now)
    check(not (cached(p4) and cached(p4).get("owner") == "ada" and (cached(p4).get("pending") or {})), "tab 1: nothing stored for ada from the open tab", cached(p4))
    c4.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
