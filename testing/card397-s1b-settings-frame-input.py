#!/usr/bin/env python3
"""Card 397 slice 1b real-browser check: the shared Settings window frame in Sheets (mockups 1-2).
Real server, real browser, a fresh person. Reads the window through its test targets and the server's
/api/me/settings, never page text.
  (a) Sheets: right-click the picture, click "This spreadsheet": the list shows Formats for new sheets,
      Suggestions, Toolbar, Spelling, Appearance, Photos, Folders (each a target, on the screen)
  (b) Suggestions in one click; clicking the Smart Fill tick box saves at once (account name
      sheets.smart_suggestions_off becomes true on the server)
  (c) Formats: real clicks pick US English; Appearance (handed to the account part) and back keep the choice;
      Save: the account holds sheets.formats locale 1
  (d) Cancel: a US choice made and Cancel pressed is not saved (the account still holds locale 1 from (c), a
      second choice of German is dropped)
  (e) smoke: click into the grid, type, wheel-scroll, each asserted
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card397-s1b-settings-frame-input.py
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, sys, time
from starbase_browser import session, _login
from starbase_ui import click_target, wait_target, targets

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.4)
    return None


def server(ctx):
    r = ctx.request.get(BASE + "/api/me/settings")
    return (r.json().get("settings") or {}) if r.ok else {}


def sval(ctx, name):
    return ((server(ctx).get(name)) or {}).get("v")


def locale(ctx):
    v = sval(ctx, "sheets.formats")
    try:
        return (json.loads(v) if isinstance(v, str) else (v or {})).get("locale")
    except Exception:
        return None


def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png")
    p.screenshot(path=f)
    print("shot", f, flush=True)


def open_settings(p):
    click_target(p, "account:avatar", button=3)
    if not check(bool(wait_target(p, "settings:tab:This spreadsheet", 20)), "setup: Settings open"):
        sys.exit(3)
    click_target(p, "settings:tab:This spreadsheet")
    if not check(bool(wait_target(p, "settings:section:sheets.formats", 20)), "setup: the new window shows"):
        sys.exit(3)


b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    user = "c397b%s" % str(int(time.time()))[-6:]
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P 397", "password": "bobpassword1"}), headers={"Content-Type": "application/json"})
    if not check(r.ok, "setup: a fresh person"):
        sys.exit(3)
    ctx = s.browser.new_context(viewport={"width": 1300, "height": 900})
    _login(ctx, s.base, user, "bobpassword1")
    r = ctx.request.post(BASE + "/api/new?kind=sheet&name=c397b-%d&folder=&token=c397b%d" % (int(time.time()), int(time.time() * 1000)))
    fid = r.json().get("id") if r.status == 201 else None
    if not check(fid is not None, "setup: a spreadsheet of the person's own"):
        sys.exit(3)
    p = ctx.new_page()
    s.goto("/?file=%s&test" % fid, page=p)
    p.wait_for_function("!!window.starsheets", timeout=180_000)
    open_settings(p)
    # (a) the list
    t = targets(p)
    for sec in ["sheets.formats", "sheets.suggest", "sheets.toolbar", "spelling", "appearance", "photos", "folders"]:
        r_ = t.get("settings:section:" + sec)
        check(bool(r_), f"(a) the list shows {sec} (click_target later refuses a target off the screen)", r_)
    check("settings:section:backups" not in t, "(a) Backups (owner only) is not listed for this person")
    snap(s, p, f"c397b-{b}-a-first-open")
    # (b) Suggestions in one click, applies at once
    click_target(p, "settings:section:sheets.suggest")
    if not check(bool(wait_target(p, "settings:smartfill", 20)), "(b) one click shows the Suggestions tick boxes"):
        sys.exit(3)
    click_target(p, "settings:smartfill")
    check(wait(lambda: sval(ctx, "sheets.smart_suggestions_off") is True, 20) is True, "(b) Smart Fill off is on the account at once", sval(ctx, "sheets.smart_suggestions_off"))
    snap(s, p, f"c397b-{b}-b-suggestions")
    # (c) a Formats choice survives a visit to Appearance; Save keeps it
    click_target(p, "settings:section:sheets.formats")
    wait_target(p, "select:set_locale", 20)
    click_target(p, "select:set_locale")
    click_target(p, "select:set_locale:English (United States)")
    click_target(p, "settings:section:appearance")
    if not check(bool(wait_target(p, "settings:tab:This spreadsheet", 20)), "(c) Appearance opens the account part's window"):
        sys.exit(3)
    click_target(p, "settings:tab:This spreadsheet")
    wait_target(p, "settings:section:sheets.formats", 20)
    snap(s, p, f"c397b-{b}-c-back-with-choice")
    click_target(p, "settings:save")
    check(wait(lambda: locale(ctx) == 1, 20) is True, "(c) Save kept the US choice made before the visit", locale(ctx))
    # (d) Cancel keeps nothing
    open_settings(p)
    click_target(p, "select:set_locale")
    click_target(p, "select:set_locale:Deutsch (Deutschland)")
    click_target(p, "settings:cancel")
    time.sleep(3)
    check(locale(ctx) == 1, "(d) Cancel dropped the German choice", locale(ctx))
    # (e) smoke: click into the grid, type, wheel-scroll
    st = lambda: json.loads(p.evaluate("async () => await window.starsheets.wait(window.starsheets.state())")).get("ok") or {}
    p.mouse.click(400, 400)
    time.sleep(0.5)
    p.keyboard.type("397")
    p.keyboard.press("Enter")
    time.sleep(1.5)
    check("397" in json.dumps(st()), "(e) typing into the grid reached the sheet")
    before = p.screenshot()
    p.mouse.move(600, 500)
    p.mouse.wheel(0, 800)
    time.sleep(1.5)
    check(p.screenshot() != before, "(e) wheel-scroll changed the picture")
print("SUMMARY", "FAIL %d" % len(FAILS), flush=True)
sys.exit(1 if FAILS else 0)
