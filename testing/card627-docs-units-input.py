#!/usr/bin/env python3
"""Card 627, real mouse and keys: Settings > Docs > Editing > Measurements, centimetres or inches.
Own accounts of the test server; the browser's language is American English unless a step says otherwise.
Exit 1: the product fails; exit 3 / INVALID: the test's own set-up failed."""
import json, os, sys, time
import starbase_ui

FAILS = []
B = "firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium"
AUTO, CM, IN = "auto", "cm", "in"


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup: " + what, str(d)[:300], flush=True); sys.exit(3)


with starbase_ui.Session(B, base=os.environ["SBK_BASE"], theme=os.environ.get("STARBASE_THEME") or "light", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
    first = u.ctx
    unit = lambda: u.snapshot("unit")
    # The account's answer asks for no frame of its own; reading the state draws one, and the next reading has it.
    shows = lambda want: u.wait_for(lambda: unit() == want, 8)
    has = lambda t: t in (u.snapshot("targets") or {})
    account = lambda: (u.ctx.request.get(u.base + "/api/info").json()["settings"].get("units") or {}).get("v")
    # Longer than the wait before a choice is sent, and the answer.
    kept = lambda want: u.wait_for(lambda: account() == want, 15)

    def give(name, value):
        """A choice made on another computer of the same person."""
        r = u.ctx.request.post(u.base + "/api/me/settings", data=json.dumps({"for": u.user, "changes": {name: {"v": value}}}), headers={"content-type": "application/json"})
        setup(r.status == 200, f"the account takes {name}={value}", (r.status, r.text()[:200]))

    def docs(path=None):
        u.open("docs", path=path) if path else u.open("docs")
        setup(u.wait_for(lambda: u.snapshot("pages"), 30), "a document opens"); time.sleep(2)

    def here(): return "/" + u.pg.url.split("/", 3)[3]

    def settings():
        u.click_text("menu:File"); time.sleep(.6); u.click_text("Settings"); time.sleep(1.2); u.click_text("settings:section:docs.editing"); time.sleep(.6)

    def choose(which): u.click_text("settings:units-" + which); time.sleep(.6)
    def close(): u.click_text("settings:close"); time.sleep(1)

    def page_setup(name):
        """Page setup with its margins to type in, for a look."""
        u.click_text("menu:File"); time.sleep(.6); u.click_text("Page setup"); time.sleep(1)
        u.click_text("page:margins"); time.sleep(.5); u.click_text("page:margins:Custom"); time.sleep(.6); u.shot(name)

    def away_and_back():
        """Another window for a moment. The page must be seen without the focus for a frame, or it never left."""
        asked = []; f = lambda r: "/api/info" in r.url and asked.append(r.url)
        u.pg.on("request", f)
        # The app looks where the keyboard really is, so it goes to a box of the test's own and back.
        u.pg.evaluate("() => { const i = document.createElement('input'); i.id = 'elsewhere'; document.body.append(i); i.focus() }"); time.sleep(.5)
        # Reading the state draws a frame: a page that draws nothing meanwhile never sees that it lost the keyboard.
        for _ in range(3): unit(); time.sleep(.5)
        setup(u.pg.evaluate("document.activeElement.id") == "elsewhere", "the page let the keyboard go", u.pg.evaluate("document.activeElement.outerHTML.slice(0, 200)"))
        u.pg.evaluate("() => { document.getElementById('elsewhere').remove(); document.querySelector('canvas').focus() }")
        for _ in range(6): unit(); time.sleep(.5)
        u.pg.remove_listener("request", f); setup(asked, "coming back, the page asks for the account's settings again", u.snapshot("settings"))

    def another_browser(language, state=None):
        """A browser of its own in `language`; `state`: signed in as the same person."""
        ctx = u.b.new_context(viewport={"width": 1280, "height": 800}, locale=language, **({"storage_state": {"cookies": state["cookies"], "origins": []}} if state else {}))
        u.ctx, u.pg = ctx, ctx.new_page(); starbase_ui.set_theme(ctx, u.theme == "dark")
        docs(); setup(u.pg.evaluate("navigator.language") == language, "the browser's language", u.pg.evaluate("navigator.language"))

    def drive():
        """Not `u.open`: it checks how light the page is, and the shade of the question is over it."""
        u.pg.goto(u.base + "/?test"); u.hookname = "starsheets"; setup(u.wait_for(lambda: u.snapshot("targets"), 40), "Drive opens"); time.sleep(3)

    def answered():
        """Drive's one-time question (this browser's look or the account's): until it is answered, no app follows the account's English."""
        drive()
        if has("settings_ask:keep_here"): u.click_text("settings_ask:keep_here"); time.sleep(1.5)
        setup(u.wait_for(lambda: u.pg.evaluate("who => localStorage.getItem('starbase.settings.asked.' + who)", u.user), 10), "the one-time question is settled")

    u.sign_in("ada"); answered(); give("spell", {"on": True, "lang": "en-GB", "grammar": True})
    docs(); u.shot("docs-automatic")
    u.click_xy(640, 420); u.pg.keyboard.type("The garden survey"); time.sleep(.5); u.pg.keyboard.press("Control+s")
    setup(u.wait_for(lambda: u.snapshot("dirty") is False, 20), "saved")
    settings()
    if not u.wait_for(lambda: has("settings:units-in"), 5):
        u.shot("no-row"); check(False, "Settings has the row Measurements"); sys.exit(1)
    # As if never chosen (the other browser's run used this account too). Only now: a version without the row refuses the name.
    close(); give("units", None); docs(here()); settings()
    check(unit() == CM, "British English: centimetres by itself", unit()); u.shot("settings-docs")
    choose(IN); check(unit() == CM, "nothing changes behind the open Settings", unit()); u.shot("settings-docs-inches"); close()
    # The ruler shows it (picture); Page setup reads and writes it.
    check(unit() == '"', "Inches after closing", unit()); u.shot("docs-inches")
    check(u.snapshot("dirty") is False, "the document is not changed", u.snapshot("dirty")); check(kept(IN), "the account keeps it", account())
    left = lambda: round(u.hook("layout.pageInfo")["sections"][0]["left"], 1)
    page_setup("page-setup-inches"); u.click_text("page:Left"); u.pg.keyboard.press("Control+a"); u.pg.keyboard.type("2"); time.sleep(.5)
    # The account changes elsewhere while a number stands in the window; this page hears it on focus.
    give("units", CM); away_and_back()
    check(unit() == '"', "the open window keeps its inches", unit()); u.click_text("page:save"); time.sleep(1.5)
    check(left() == 144.0, "2 typed as inches is two inches", left())
    check(u.wait_for(lambda: unit() == "cm", 20), "then the other computer's centimetres are used", unit()); u.shot("docs-centimetres")
    page_setup("page-setup-centimetres"); u.key("Escape"); time.sleep(1)
    setup(not has("page:save"), "Page setup is closed")
    settings(); choose(IN); close(); setup(kept(IN), "kept", account()); docs(here())
    check(shows('"'), "Inches after a reload", unit())

    # A second browser of the same person, German: the own choice wins there too, Automatic is Germany's.
    who = u.ctx.storage_state(); another_browser("de-DE", who)
    check(shows('"'), "a German browser of the same person: inches", unit())
    settings(); choose(AUTO); close(); check(unit() == "cm", "Automatic in a German browser: centimetres", unit()); setup(kept(AUTO), "kept")
    settings(); u.shot("settings-docs-german"); close()
    u.ctx.close(); u.ctx = first; u.pg = first.pages[0]
    docs(); check(shows("cm"), "Automatic again in the first browser", unit())
    give("spell", {"on": True, "lang": "en-US", "grammar": True}); docs(); check(shows('"'), "American English: inches by itself", unit())
    settings(); u.shot("settings-docs-american"); choose(CM); close(); setup(kept(CM), "kept")
    check(unit() == "cm", "Centimetres with American English", unit())

    # Chosen before the account has answered, while it holds something else: the click wins.
    held = []
    u.pg.route("**/api/info*", lambda r: held.append(r)); docs(here()); setup(held, "the account's answer is held back")
    settings(); choose(IN); close(); check(unit() == '"', "used before the account answers", unit()); setup(account() == CM, "the account doesn't know yet", account())
    u.pg.unroute("**/api/info*")
    for r in held:
        try: r.continue_()
        except Exception as e: print("already let go:", str(e)[:80], flush=True)
    check(kept(IN), "the click reaches the account", account()); check(unit() == '"', "and stays in use", unit())

    # Another account has its own: not ada's centimetres.
    settings(); choose(CM); close(); setup(kept(CM), "kept", account())
    u.sign_in("bob"); answered(); give("units", None); give("spell", {"on": True, "lang": "en-US", "grammar": True}); docs(); check(shows('"'), "another account is not given ada's centimetres", unit())
sys.exit(1 if FAILS else 0)
