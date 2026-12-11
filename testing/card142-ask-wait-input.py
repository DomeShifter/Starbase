#!/usr/bin/env python3
"""Card 142 fix (prod check of card 325, 11 Dec): when may the one-time settings question show, and does it ever block
another feature's button? Real server, real browser, real clicks on house::target names. State is read from the app's
test state (settings_ask {asking, settled}, external {verdict}), never from page text.
  (a) a truly fresh browser (storage empty), account WITH a saved scheme: nothing is asked (nothing here to ask about)
  (b) the kit's usual browser (it stores an unmarked colour scheme before every page load, as an old computer would),
      account with a different saved scheme: the question is pending. This is what the 325 prod check met.
  (c) with that question pending, open a spreadsheet whose web pictures are blocked: the question is not drawn there and a
      real click on Allow allows
  (d) back on the Drive home the question shows (asked once, not lost)
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card142-ask-wait-input.py
Exit 1 on any FAIL, 3 when setup fails (the test is broken, not the product)."""
import json, os, sys, time
from starbase_browser import session, _login
from starbase_ui import click_target

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok and what.startswith("setup:"): print("INVALID: " + what, str(d)[:300], flush=True)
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
J = {"Content-Type": "application/json"}
def state(p):
    p.wait_for_function(f"!!{H}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.state())")).get("ok") or {}
def hook(p, target, **kw):
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.run({json.dumps(target)},{json.dumps(kw)}))"))
def ask(p): return state(p).get("settings_ask") or {}
def eng(p): return state(p).get("settings") or {}
def ext(p): return state(p).get("external") or {}
def targets(p): return state(p).get("targets") or {}

def person(s, tag):
    user = "c142w%s%s" % (tag, str(int(time.time()))[-6:])
    r = s.owner_ctx().request.post(s.base + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers=J)
    return user if r.ok else None

def put(ctx, base, word):
    r = ctx.request.post(base + "/api/me/settings", data=json.dumps({"changes": {"scheme": {"v": word, "t": int(time.time() * 1000)}}}), headers=J)
    return r.ok

def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

b = os.environ.get("SBK_BROWSER") or "chromium"
# Part (b) needs the kit's "old computer" state: a scheme stored without the account mark (the kit stopped seeding it by default on 11 Dec).
os.environ.setdefault("SBK_SEED_LOCAL_SCHEME", "1")
with session(browser=b, verify_theme=False) as s:
    # ---- (a) a fresh browser with nothing stored; the account has Light saved
    u1 = person(s, "a")
    if not check(u1 is not None, "setup: a fresh person for (a)"): sys.exit(3)
    cA = s.browser.new_context(viewport={"width": 1300, "height": 900})  # no init script: storage really empty
    _login(cA, s.base, u1, "bobpassword1")
    if not check(put(cA, s.base, "light"), "setup: (a) the account has a saved scheme"): sys.exit(3)
    pA = cA.new_page(); s.goto("/?test", page=pA)
    if not check(wait(lambda: eng(pA).get("owner") == u1, 60) is True, "setup: (a) the engine knows the person", eng(pA)): sys.exit(3)
    check(wait(lambda: ask(pA).get("settled") == u1, 30) is True, f"{b} (a) fresh browser: settled, nothing asked", ask(pA))
    time.sleep(3)
    check(ask(pA).get("asking") == [] and "settings_ask:use_account" not in targets(pA), f"{b} (a) no question drawn", ask(pA))
    snap(s, pA, f"c142w-{b}-a-fresh"); cA.close()

    # ---- (b) the kit's own browser (s.ctx stores an unmarked 'dark' before every load); the account has Light saved
    if not check(put(s.ctx, s.base, "light"), "setup: (b) the account has a saved scheme"): sys.exit(3)
    p = s.page; s.goto("/?test")
    check(wait(lambda: ask(p).get("asking") == ["scheme"], 60) is True, f"{b} (b) an unmarked stored scheme that differs: the question is pending", ask(p))

    # ---- (c) a spreadsheet with blocked web pictures (a copy of the person's own sheet), the question still pending
    r = p.request.post(s.base + "/api/new?kind=sheet&name=%s&folder=&token=c142w%d" % (s.unique("c142w")[:20], int(time.time() * 1000)))
    if not check(r.status == 201, f"setup: source sheet ({r.status})"): sys.exit(3)
    src = r.json()["id"]
    s.goto(f"/?file={src}&test")
    # The file may still be loading when the hook first answers (as card325b's script, give it time), so the edit is
    # sent again until it is pending; "saved" alone can be the empty sheet before the edit lands.
    time.sleep(3); got = []
    def edit():
        got.append(hook(p, "cell.set", cell="D1", input='=IMAGE("https://example.invalid/c142.png")'))
        return wait(lambda: state(p).get("dirty") is True, 4)
    if not check(wait(edit, 40) is True, "setup: the edit is pending a save", got[-2:]): sys.exit(3)
    if not check(wait(lambda: state(p).get("saveIcon") == "saved", 60) is True, "setup: source saved"): sys.exit(3)
    r = p.request.post(f"{s.base}/api/files/{src}/copy")
    if not check(r.status in (200, 201), f"setup: copy made ({r.status})"): sys.exit(3)
    s.goto(f"/?file={r.json()['id']}&test")
    if not check(wait(lambda: ext(p).get("verdict") == "Blocked" and ext(p).get("held", 0) > 0, 30) is True, "setup: (c) the bar is up", ext(p)): sys.exit(3)
    check(ask(p).get("asking") == ["scheme"], f"{b} (c) the question is still pending (not answered, not lost)", ask(p))
    check("settings_ask:use_account" not in targets(p), f"{b} (c) the question is not drawn while a file is open")
    snap(s, p, f"c142w-{b}-c-before")
    click_target(p, "external:allow")
    check(wait(lambda: ext(p).get("verdict") == "Allowed", 30) is True, f"{b} (c) a real click on Allow allows", ext(p))
    snap(s, p, f"c142w-{b}-c-after")

    # ---- (d) back on the Drive home: the question shows
    s.goto("/?test")
    check(wait(lambda: "settings_ask:use_account" in targets(p), 30) is True, f"{b} (d) on the Drive home the question shows", ask(p))
    snap(s, p, f"c142w-{b}-d-home")

print("RESULT", "FAIL" if FAILS else "PASS", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
