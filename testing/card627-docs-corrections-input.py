#!/usr/bin/env python3
"""Card 627, real mouse and keys: Settings > Docs > Editing > Correct while I type, and Undo right after a correction.
Own accounts of the test server. Exit 1: the product fails; exit 3 / INVALID: the test's own set-up failed."""
import json, os, sys, time
import starbase_ui

FAILS = []
B = "firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium"
TYPED = '"hi" teh -- 1/2 (c) end'
CORRECTED = "“Hi” the – ½ © end"


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup: " + what, str(d)[:300], flush=True); sys.exit(3)


with starbase_ui.Session(B, base=os.environ["SBK_BASE"], theme=os.environ.get("STARBASE_THEME") or "light", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
    first = u.ctx
    text = lambda: (u.snapshot("text") or "")
    has = lambda t: t in (u.snapshot("targets") or {})
    account = lambda: (u.ctx.request.get(u.base + "/api/info").json()["settings"].get("corrections") or {}).get("v")
    # Longer than the wait before a choice is sent, and the answer.
    kept = lambda name, want: u.wait_for(lambda: (account() or {}).get(name) == want, 15)

    def docs(path=None):
        u.open("docs", path=path) if path else u.open("docs")
        setup(u.wait_for(lambda: u.snapshot("pages"), 30), "a document opens"); time.sleep(2)

    def here(): return "/" + u.pg.url.split("/", 3)[3]
    def typ(keys): u.pg.keyboard.type(keys, delay=70); time.sleep(.4)

    def line(keys):
        """A new line at the end with `keys`; gives what stands there."""
        u.pg.keyboard.press("Control+End"); time.sleep(.2); u.pg.keyboard.press("Enter"); time.sleep(.3); typ(keys)
        return text().rstrip("\n").split("\n")[-1]

    def settings():
        u.click_text("menu:Tools"); time.sleep(.6); u.click_text("AutoCorrect…"); time.sleep(1.5)

    def click(part): u.click_text("settings:corrections-" + part); time.sleep(.6)
    def close(): u.click_text("settings:close"); time.sleep(1)

    def another_browser(state):
        """A browser of its own, signed in as the same person."""
        u.ctx = u.b.new_context(viewport={"width": 1280, "height": 800}, storage_state={"cookies": state["cookies"], "origins": []})
        u.pg = u.ctx.new_page(); starbase_ui.set_theme(u.ctx, u.theme == "dark"); docs(); u.click_xy(640, 420)

    u.sign_in("ada"); docs(); u.click_xy(640, 420); time.sleep(.5)

    # What was typed comes back with one Undo.
    typ("First"); got = line('Say "'); setup(got == "Say “", "a quote is curled", got)
    u.pg.keyboard.press("Control+z"); time.sleep(.5)
    got = text().rstrip("\n").split("\n")[-1]; check(got == 'Say "', "Ctrl+Z right after a quote gives back the straight one", got)
    line("take teh"); u.pg.keyboard.press("Enter"); time.sleep(.5)
    got = text().split("\n"); setup("Take the" in got or "take the" in got, "Enter corrects the word", got)
    lines = len(got); u.pg.keyboard.press("Control+z"); time.sleep(.5); got = text().split("\n")
    check(any(l.endswith("ake teh") for l in got) and len(got) == lines, "Ctrl+Z after Enter gives back the word, the new line stays", got)

    settings(); u.shot("settings")
    if not has("settings:corrections-on"):
        check(False, "Tools > AutoCorrect opens Settings at Correct while I type", sorted(u.snapshot("targets") or {})[:20]); sys.exit(1)
    check(True, "Tools > AutoCorrect opens Settings at Correct while I type")
    was = text(); typ("abc"); check(text() == was, "nothing typed in Settings reaches the page")
    # As at first (the other browser's run used this account too).
    r = u.ctx.request.post(u.base + "/api/me/settings", data=json.dumps({"for": u.user, "changes": {"corrections": {"v": None}}}), headers={"content-type": "application/json"})
    setup(r.status == 200, "the account forgets the choice", r.status); docs(here()); u.click_xy(640, 420)

    got = line(TYPED); check(got == CORRECTED, "at first everything is corrected", got)
    settings(); click("more"); u.pg.mouse.wheel(0, 900); time.sleep(.8); u.shot("settings-more")
    setup(has("settings:corrections-full_stop"), "More corrections is open"); u.pg.mouse.wheel(0, -2000); time.sleep(.5); close()
    settings(); click("on"); u.shot("settings-off"); close(); setup(kept("on", False), "kept", account())
    was = text().rstrip("\n"); got = line(TYPED); check(got == TYPED, "switched off: as typed", got)
    check(text().startswith(was), "what was there is not changed", text())
    docs(here()); u.click_xy(640, 420); got = line(TYPED); check(got == TYPED, "off after a reload", got)

    # A second browser of the same person; there it is switched on again, without quotes.
    who = u.ctx.storage_state(); another_browser(who)
    got = line(TYPED); check(got == TYPED, "off in another browser of the same person", got)
    settings(); click("on"); click("quotes"); close(); setup(kept("quotes", False) and kept("on", True), "kept", account())
    got = line(TYPED); check(got == CORRECTED.replace("“Hi”", '"Hi"'), "on again, without curly quotes", got)
    u.ctx.close(); u.ctx = first; u.pg = first.pages[0]; docs(here()); u.click_xy(640, 420)
    got = line(TYPED); check(got == CORRECTED.replace("“Hi”", '"Hi"'), "the first browser follows", got)

    # Until the account answers, a click counts; what was chosen elsewhere stays.
    held = []
    u.pg.route("**/api/info*", lambda r: held.append(r)); docs(here()); setup(held, "the account's answer is held back")
    settings(); click("dashes"); close(); u.click_xy(640, 420)
    got = line("Red -- blue c"); check(got == "Red -- blue c", "used before the account answers", got)
    u.pg.unroute("**/api/info*")
    for r in held:
        try: r.continue_()
        except Exception as e: print("already let go:", str(e)[:80], flush=True)
    check(kept("dashes", False) and account().get("quotes") is False, "the click reaches the account and the other choice stays", account())

    u.sign_in("bob"); docs(); u.click_xy(640, 420)
    typ("First"); got = line(TYPED); check(got == CORRECTED, "another account has its own", got)
sys.exit(1 if FAILS else 0)
