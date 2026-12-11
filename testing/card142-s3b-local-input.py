#!/usr/bin/env python3
"""Card 142 step 3b real-browser check (Settings > Appearance: "Only on this computer", Reset my settings with Undo).
Real server, real clicks on house::target names only. Run: SBK_BROWSER=chromium|firefox SLOT=<slot>
  ~/.claude/tools/starbase-browser-kit run JOB testing/card142-s3b-local-input.py
  (a) ada's account says Light; in context 1 the switch goes on; another computer (context 2, same person) then saves Dark
      to the account: after focus context 2 follows Dark, context 1 keeps its own Light
  (b) Reset in context 1 (no confirm): the server holds dated empty values for what was set, the switch is off here, the
      message offers Undo
  (c) Undo (within 8 s) puts the account's values and this computer's switch and Light back
  (d) review r1 M1: a DOUBLE-click on Reset, then Undo: the server has the original Dark and compact back, and the
      switch and Light come back here (the second click must not replace the first reset's Undo)
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session, state, click_target, wait_target, targets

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

J = {"content-type": "application/json"}
def scheme(p): return (state(p).get("account") or {}).get("scheme") or {}
def server(ctx, base):
    r = ctx.request.get(base + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}
def val(area, name): return (area.get(name) or {}).get("v")
def choose(p, name, value):
    return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run('settings:set',{json.dumps({'name': name, 'value': value})}))"))
def refocus(p):
    p.evaluate("""() => { window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange'));
        window.__sbf = document.activeElement; if (window.__sbf && window.__sbf.blur) window.__sbf.blur();
        const c = document.querySelector('canvas'); if (c) c.blur(); }""")
    time.sleep(1.5)
    p.evaluate("""() => { window.dispatchEvent(new Event('focus'));
        const c = window.__sbf || document.querySelector('canvas'); if (c && c.focus) c.focus(); }""")
    p.bring_to_front()
def open_settings(s, p):
    click_target(p, "account:avatar", button=3)
    wait_target(p, "appearance:here")

b = os.environ.get("SBK_BROWSER") or "chromium"
with Session(b, base=os.environ.get("SBK_BASE"), outdir=os.environ.get("SBK_SHOTS", "shots")) as s:
    s.sign_in("ada")
    base, c1, p1 = s.base, s.ctx, s.pg
    s.open("drive")
    # Setup: the account says Light, with a second setting so Reset has two things to clear.
    if not check(bool(wait(lambda: (state(p1).get("account") or {}).get("signedIn"), 60)), "context 1: ada is signed in"): sys.exit(3)
    wait(lambda: scheme(p1).get("choice") is not None, 30)
    choose(p1, "scheme", "light"); choose(p1, "compact", True)
    check(bool(wait(lambda: val(server(c1, base), "scheme") == "light" and val(server(c1, base), "compact") is True, 30)), "setup: the account holds Light and compact", server(c1, base))
    c2 = s.b.new_context(viewport={"width": 1280, "height": 800})
    r = c2.request.post(base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J); assert r.status == 200
    p2 = c2.new_page(); p2.goto(base + "/?test", wait_until="commit"); p2.wait_for_function("window.starsheets", timeout=180000)
    check(bool(wait(lambda: scheme(p2).get("choice") == "light", 30)), "context 2: starts on the account's Light", scheme(p2))
    # (a) switch on in context 1
    open_settings(s, p1)
    s.shot(f"c142s3b-{b}-settings-off")
    click_target(p1, "appearance:here")
    check(bool(wait(lambda: scheme(p1).get("only_here") is True, 10)), "context 1: the switch is on", scheme(p1))
    click_target(p1, "Save")
    s.shot(f"c142s3b-{b}-settings-on")
    # another computer (context 2) saves Dark to the account, stamped later than everything so far
    time.sleep(1.2)
    r = c2.request.post(base + "/api/me/settings", data=json.dumps({"for": "ada", "changes": {"scheme": {"v": "dark", "t": int(time.time() * 1000)}}}), headers=J)
    check(r.ok, "context 2: Dark is saved to the account", r.status)
    check(val(server(c1, base), "scheme") == "dark", "the server now says Dark", server(c1, base).get("scheme"))
    for _ in range(4):
        refocus(p2)
        if wait(lambda: scheme(p2).get("choice") == "dark", 8): break
    check(scheme(p2).get("choice") == "dark" and scheme(p2).get("dark") is True, "(a) context 2 (switch off) follows the account's Dark after focus", scheme(p2))
    for _ in range(3):
        refocus(p1); time.sleep(3)
    sc = scheme(p1)
    check(sc.get("choice") == "light" and sc.get("only_here") is True and sc.get("dark") is False, "(a) context 1 (switch on) keeps this computer's Light", sc)
    # (b) Reset in context 1, no confirm
    t0 = int(time.time() * 1000)
    open_settings(s, p1)
    click_target(p1, "appearance:reset")
    check(bool(wait(lambda: (state(p1).get("snackbar") or {}).get("action") == "Undo", 8)), "(b) a message offers Undo", state(p1).get("snackbar"))
    sn = (state(p1).get("snackbar") or {}).get("text", "")
    check("Undo is available for 8 seconds." in sn, "(b) the message's second line is there", sn)
    s.shot(f"c142s3b-{b}-reset-done")
    def emptied():
        sv = server(c1, base)
        return all((sv.get(n) or {}).get("v") is None and (sv.get(n) or {}).get("t", 0) >= t0 for n in ("scheme", "compact")) and "scheme" in sv
    check(bool(wait(emptied, 20)), "(b) the server holds dated empty values for scheme and compact", {n: server(c1, base).get(n) for n in ("scheme", "compact")})
    sc = scheme(p1)
    check(sc.get("only_here") is False and sc.get("choice") == "system", "(b) the switch is off and this computer shows Match system", sc)
    # (c) Undo within 8 s
    click_target(p1, "snackbar:action")
    check(bool(wait(lambda: val(server(c1, base), "scheme") == "dark" and val(server(c1, base), "compact") is True, 20)), "(c) Undo: the account's Dark and compact are back on the server", {n: server(c1, base).get(n) for n in ("scheme", "compact")})
    sc = scheme(p1)
    check(sc.get("only_here") is True and sc.get("choice") == "light", "(c) Undo: the switch and this computer's Light are back", sc)
    s.shot(f"c142s3b-{b}-undone")
    # (d) double-click Reset, then Undo (review r1 M1)
    wait(lambda: (state(p1).get("snackbar") or {}).get("action") is None, 10)
    wait_target(p1, "appearance:reset")
    x, y = targets(p1)["appearance:reset"][:2]
    t1 = int(time.time() * 1000)
    p1.mouse.move(x, y); time.sleep(0.3); p1.mouse.dblclick(x, y)
    check(bool(wait(lambda: (state(p1).get("snackbar") or {}).get("action") == "Undo", 8)), "(d) after a double-click a message offers Undo", state(p1).get("snackbar"))
    check(bool(wait(lambda: val(server(c1, base), "scheme") is None and (server(c1, base).get("scheme") or {}).get("t", 0) >= t1, 20)), "(d) the double-click reset reached the server", server(c1, base).get("scheme"))
    time.sleep(1.5)
    click_target(p1, "snackbar:action")
    check(bool(wait(lambda: val(server(c1, base), "scheme") == "dark" and val(server(c1, base), "compact") is True, 20)), "(d) Undo after a double-click: the original Dark and compact are back on the server", {n: server(c1, base).get(n) for n in ("scheme", "compact")})
    sc = scheme(p1)
    check(sc.get("only_here") is True and sc.get("choice") == "light", "(d) Undo after a double-click: the switch and this computer's Light are back", sc)
    s.shot(f"c142s3b-{b}-double-undone")
    c2.close()
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
