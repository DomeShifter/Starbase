#!/usr/bin/env python3
"""Card 574 real-browser check: File > Settings in Docs opens the Settings window over the document, with the person's own
dictionary. Real server, plain http, real clicks and keys. What only the browser build runs: web.rs sending words.rs'
requests, settings_view::spell_save, the menu behind the person's picture, opening Drive in a new tab.
  (a) File > Settings with words typed a moment ago: same address, the window is up, the words are there
  (b) remove a word: red in the document, gone on the server; Undo: back on both; removed again: stays gone
  (c) add a word with Enter: no red line, on the server; Escape: typing goes on where the caret was, all of it is stored
  (d) a word removed and one added elsewhere (what Sheets does) while the document is open: followed after coming back,
      and nothing is sent that brings the removed one back
  (e) Folders: opens Drive in a new tab, the document stays
  (g) Settings in the menu behind the picture: the same window
  (f) reading the words fails: said so, no "Add", and the server's list is untouched; Try again shows them
  (h) Sheets, which draws the same section: remove, Undo, add, and the server holds each
Run it with the shared browser kit, SBK_BROWSER=chromium or firefox.
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, sys, time
from starbase_browser import session, _login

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
        time.sleep(0.3)
    return None

H = "(window.stardocs||window.starsheets)"
def state(p):
    p.wait_for_function(f"!!{H}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {H}.wait({H}.state())")).get("ok") or {}
def spell(p): return state(p).get("spell") or {}
def text(p): return state(p).get("text") or ""
def targets(p): return state(p).get("targets") or {}
def red(p, w): return w in (spell(p).get("misspelled") or [])
def is_open(p): return ((state(p).get("shell") or {}).get("dialogs") or {}).get("settings") is True
def words(ctx):
    r = ctx.request.get(BASE + "/api/words")
    return r.json().get("words") if r.ok else None
def post(ctx, path, body): return ctx.request.post(BASE + path, data=json.dumps(body), headers={"Content-Type": "application/json"})
def finish():
    print("FAILED: " + "; ".join(FAILS) if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)
def blind(why, d=""):
    print("INVALID:", why, str(d)[:300], flush=True)
    sys.exit(3)
def click(p, name, secs=20, must=True):
    xy = wait(lambda: targets(p).get(name), secs)
    if not xy:
        check(False, f"Docs shows {name}", sorted(targets(p).keys())[:60])
        if must: finish()
        return False
    p.mouse.click(xy[0], xy[1]); time.sleep(0.7)
    return True
def remove(p, word):
    """In My dictionary: the pointer on the row, then its bin."""
    xy = wait(lambda: targets(p).get(f"dict:row:{word}"), 20)
    if not xy: blind(f"no row for {word}", sorted(targets(p))[:60])
    p.mouse.move(xy[0], xy[1]); time.sleep(0.5)
    click(p, f"dict:delete:{word}")
def add(p, word):
    click(p, "dict:add"); p.keyboard.type(word, delay=25); p.keyboard.press("Enter"); time.sleep(0.5); p.keyboard.press("Escape"); time.sleep(0.5)
def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)
def refocus(p):
    p.evaluate("""() => { window.__sbf = document.activeElement; if (window.__sbf) window.__sbf.blur(); window.dispatchEvent(new Event('blur')); }""")
    time.sleep(1.2)
    p.evaluate("""() => { const c = window.__sbf || document.querySelector('canvas'); if (c && c.focus) c.focus(); window.dispatchEvent(new Event('focus')); }""")

b = os.environ.get("SBK_BROWSER") or "chromium"
PW = "robinpassword1"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    n = str(int(time.time()))[-7:]
    user = "c574" + b[0] + n
    r = post(s.owner_ctx(), "/api/users", {"username": user, "name": "Robin Example", "password": PW})
    if not r.ok: blind("no person", r.status)
    ctx = s.browser.new_context(viewport={"width": 1300, "height": 860}, color_scheme="light")
    _login(ctx, BASE, user, PW)
    for w in ("qzold", "qzkept", "qzgone"): post(ctx, "/api/words", {"word": w})
    if words(ctx) != ["qzgone", "qzkept", "qzold"]: blind("words not seeded", words(ctx))
    r = ctx.request.post(BASE + f"/api/new?kind=doc&name=c574-{b}-{n}&folder=&token=c574{b}{n}")
    if r.status != 201: blind("no document", r.status)
    path = f"/docs/?file={r.json()['id']}&test"
    p = ctx.new_page(); p.goto(BASE + path)
    if not wait(lambda: spell(p).get("load") == "ok" and spell(p).get("dictionary") == "ready", 90): blind("spelling never ready", spell(p))
    rect = ((state(p).get("shell") or {}).get("pageRects") or [[300, 200, 700, 600]])[0]
    p.mouse.click(rect[0] + rect[2] / 2, max(rect[1], 180) + 130); time.sleep(0.5)
    FIRST = "The qzold qznew qzgone qzkept"
    p.keyboard.type(FIRST, delay=25)
    if not wait(lambda: FIRST in text(p), 15): blind("typing never arrived", text(p))
    if not (red(p, "qznew") and not red(p, "qzold")): blind("red words not as seeded", spell(p).get("misspelled"))
    # (a)
    url = p.url
    click(p, "menu:File"); click(p, "Settings"); time.sleep(2)
    snap(s, p, f"c574-{b}-file-settings")
    if not check(p.url == url, "(a) the page stays on the document", p.url): finish()
    check(is_open(p), "(a) the Settings window is up")
    check(FIRST in text(p), "(a) nothing typed is lost")
    # (b)
    click(p, "settings:section:spelling")
    snap(s, p, f"c574-{b}-light")
    click(p, "spell:dictionary")
    remove(p, "qzold")
    check(wait(lambda: red(p, "qzold"), 10), "(b) removed: red in the document at once")
    check(wait(lambda: "qzold" not in words(ctx), 10), "(b) removed on the server", words(ctx))
    click(p, "dict:undo")
    check(wait(lambda: "qzold" in words(ctx) and not red(p, "qzold"), 10), "(b) Undo: back on both", words(ctx))
    remove(p, "qzold"); time.sleep(3)
    check("qzold" not in words(ctx) and red(p, "qzold"), "(b) removed again: stays gone", words(ctx))
    # (c)
    add(p, "qznew")
    check(wait(lambda: "qznew" in words(ctx) and not red(p, "qznew"), 10), "(c) added: on the server, no red line", words(ctx))
    p.keyboard.press("Escape"); time.sleep(0.8)
    check(is_open(p) and "dict:add" not in targets(p), "(c) Escape closes My dictionary first, and Settings stays")
    p.keyboard.press("Escape"); time.sleep(0.8)
    check(not is_open(p), "(c) Escape closes the window")
    p.keyboard.type(" after", delay=25)
    want = FIRST + " after"
    check(wait(lambda: want in text(p), 10), "(c) typing goes on where the caret was", text(p)[:80])
    check(wait(lambda: state(p).get("dirty") is False, 40), "(c) the document is saved")
    p2 = ctx.new_page(); p2.goto(BASE + path)
    check(wait(lambda: want in text(p2), 60), "(c) the server holds every word", text(p2)[:80])
    p2.close()
    # (d)
    p.bring_to_front()
    ctx.request.delete(BASE + "/api/words/qzgone"); post(ctx, "/api/words", {"word": "qzelse"})
    refocus(p)
    check(wait(lambda: red(p, "qzgone") and "qzelse" in spell(p)["userWords"], 15), "(d) the open document follows another app", spell(p).get("userWords"))
    time.sleep(3)
    check(words(ctx) == ["qzelse", "qzkept", "qznew"], "(d) nothing sent back brings the word back", words(ctx))
    # (e)
    click(p, "menu:File"); click(p, "Settings"); click(p, "settings:section:folders")
    try:
        with ctx.expect_page(timeout=15000) as tab: click(p, "settings:in-drive")
        t = tab.value; t.wait_for_load_state()
        check("/docs/" not in t.url, "(e) Drive opened in a new tab", t.url)
        check(p.url == url and is_open(p), "(e) the document stays", p.url)
        time.sleep(8); snap(s, t, f"c574-{b}-drive-folders"); t.close()
    except Exception as e:
        check(False, "(e) Drive opened in a new tab", e)
    p.bring_to_front(); click(p, "settings:close")
    # (g)
    if click(p, "bar:account", must=False): click(p, "account:row:settings", must=False)
    check(p.url == url and is_open(p), "(g) the picture's menu opens the same window", p.url)
    p.close()
    # (h)
    r = ctx.request.post(BASE + f"/api/new?kind=sheet&name=c574s-{b}-{n}&folder=&token=c574s{b}{n}")
    if r.status != 201: blind("no spreadsheet", r.status)
    p = ctx.new_page(); p.goto(BASE + f"/?file={r.json()['id']}&test")
    xy = wait(lambda: targets(p).get("account:avatar"), 90)
    if not xy: blind("the spreadsheet never opened", sorted(targets(p))[:40])
    p.mouse.click(xy[0], xy[1], button="right"); time.sleep(1)
    click(p, "settings:tab:This spreadsheet"); click(p, "settings:section:spelling"); click(p, "spell:dictionary")
    if not wait(lambda: "dict:row:qznew" in targets(p), 20): blind("Sheets shows no words", sorted(targets(p))[:40])
    snap(s, p, f"c574-{b}-sheets")
    remove(p, "qznew")
    check(wait(lambda: "qznew" not in words(ctx), 10), "(h) Sheets: removed on the server", words(ctx))
    click(p, "dict:undo")
    check(wait(lambda: "qznew" in words(ctx), 10), "(h) Sheets: Undo puts it back", words(ctx))
    add(p, "qzsheet")
    check(wait(lambda: "qzsheet" in words(ctx), 10), "(h) Sheets: a word is added", words(ctx))
    remove(p, "qzsheet")
    check(wait(lambda: words(ctx) == ["qzelse", "qzkept", "qznew"], 10), "(h) Sheets: and removed", words(ctx))
    p.close()
    # (f)
    p = ctx.new_page(); p.route("**/api/words", lambda r: r.fulfill(status=500, body="{}")); p.goto(BASE + path)
    if not wait(lambda: spell(p).get("load") == "offline", 90): blind("the read did not fail", spell(p))
    click(p, "menu:File"); click(p, "Settings"); click(p, "settings:section:spelling"); click(p, "spell:dictionary")
    check("dict:retry" in targets(p) and "dict:row:qzkept" not in targets(p) and "dict:import" not in targets(p), "(f) a failed read is not an empty list")
    snap(s, p, f"c574-{b}-unread")
    time.sleep(3)
    check(words(ctx) == ["qzelse", "qzkept", "qznew"], "(f) the server's list is untouched", words(ctx))
    p.unroute("**/api/words"); click(p, "dict:retry")
    check(wait(lambda: "dict:row:qzkept" in targets(p), 15), "(f) Try again shows the words")
    p.close()
    dark = s.browser.new_context(viewport={"width": 1300, "height": 860}, color_scheme="dark")
    _login(dark, BASE, user, PW)
    p = dark.new_page(); p.goto(BASE + path); wait(lambda: spell(p).get("load") == "ok", 90)
    click(p, "menu:File"); click(p, "Settings"); click(p, "settings:section:spelling")
    snap(s, p, f"c574-{b}-dark")
finish()
