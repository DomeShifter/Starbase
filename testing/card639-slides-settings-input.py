#!/usr/bin/env python3
"""Card 639: File > Settings in Slides, with a real mouse and real keys; the account is read through its route.

  grammar   on/off and the language are kept; Docs' grammar check stays as it was (on, off, never chosen)
  follows   a new language works at once; off leaves the checker of this page running, and the next opening has none
  tab       turned off in another tab: this window shows it
  keys      what is typed while the window is open doesn't reach the slide; Escape closes only the window
  unread    the account doesn't answer: a click on the tick keeps nothing, and works once it answers

  card639-slides-settings-input.py [--testn N] [--browser firefox] [--only grammar,keys]
Exit 0 all pass, 1 a check failed, 3 the run can't judge (the shared kit's rule).
"""
import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
J = {"content-type": "application/json"}
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, "" if ok else str(detail)[:400], flush=True)
    if not ok:
        failed.append(name)
    return ok


class Page:
    """A new presentation, and the page it is open in."""

    def __init__(self, s):
        self.s, self.mute = s, False
        r = s.ctx.request.post(f"{s.base}/api/new?kind=slides&name=set{time.time_ns() % 10**12}&folder=&token=c{time.time_ns()}")
        s.need(r.status == 201, "a new file", r.status)
        self.fid = r.json()["id"]

    def account(self):
        r = self.s.ctx.request.get(f"{self.s.base}/api/me/settings")
        assert r.ok, f"the account can't be read: {r.status}"
        return ((r.json().get("settings") or {}).get("spell") or {}).get("v")

    def put(self, **v):
        """Chosen somewhere else."""
        change = {"for": "ada", "changes": {"spell": {"v": v, "t": int(time.time() * 1000)}}}
        r = self.s.ctx.request.post(f"{self.s.base}/api/me/settings", data=json.dumps(change), headers=J)
        self.s.need(r.ok and self.account() == v, "chosen somewhere else", [r.status, self.account()])

    def route(self, route):
        if self.mute and ("/api/info" in route.request.url or "/api/me/settings" in route.request.url):
            route.abort()
        else:
            route.continue_()

    def open(self, mute=False):
        s, self.mute = self.s, mute
        s.pg.close(run_before_unload=False)
        s.pg = s.ctx.new_page()
        s.pg.route("**/api/**", self.route)
        if mute:  # a browser that remembers no choices
            s.pg.add_init_script("localStorage.clear()")
        s.open("slides", path=f"/slides/?file={self.fid}&test")
        s.need(s.wait_for(lambda: "menu:File" in self.targets(), 40), "Slides opens the file")
        s.need(mute or s.wait_for(self.started, 30), "the checker has the account's choice")
        time.sleep(2)

    def targets(self):
        return self.s.snapshot("targets") or {}

    def away_and_back(self):
        """To another tab and back: the page needs a frame without the focus to see that it returned."""
        s = self.s
        other = s.ctx.new_page()
        other.bring_to_front()
        s.pg.evaluate("""() => { window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange'));
            window.__was = document.activeElement; if (window.__was) window.__was.blur(); }""")
        time.sleep(1.5)
        other.close()
        s.pg.bring_to_front()
        s.pg.evaluate("""() => { window.dispatchEvent(new Event('focus'));
            const c = window.__was || document.querySelector('canvas'); if (c) c.focus(); }""")

    def started(self):
        return (self.s.snapshot("spelling") or {}).get("started")

    def is_open(self):
        return bool(self.s.snapshot("shell.settingsOpen"))

    def settings(self):
        s = self.s
        s.click_text("menu:File")
        s.wait_for(lambda: "item:Share" in self.targets(), 6, 0.1)
        at = self.targets().get("item:Settings")
        if not at:
            raise AssertionError("File has no Settings")
        s.click_xy(*at[:2], settle=0.3)
        s.need(s.wait_for(lambda: self.is_open() and "spell:on" in self.targets(), 10, 0.2), "Settings is open on Spelling")

    def language(self, name):
        s = self.s
        s.click_text("spell:language")
        s.need(s.wait_for(lambda: f"spell:language:{name}" in self.targets(), 6, 0.1), "the languages are listed", list(self.targets()))
        s.click_text(f"spell:language:{name}")

    def kept(self, what, **v):
        return check(what, self.s.wait_for(lambda: self.account() == v, 20, 0.3), [self.account(), "wanted", v])


def names(f):
    """The two English names in the list, UK first, as the page writes them."""
    f.s.click_text("spell:language")
    got = f.s.wait_for(lambda: [k.split(":", 2)[2] for k in f.targets() if k.startswith("spell:language:")], 6, 0.1) or []
    f.s.pg.keyboard.press("Escape")
    uk, us = next((n for n in got if "UK" in n), None), next((n for n in got if "US" in n), None)
    f.s.need(uk and us, "UK and US English are in the list", got)
    f.s.need(f.is_open(), "Escape closed only the list")
    return uk, us


def grammar(s):
    for was, want in ((True, True), (False, False), (None, True)):
        say = f"grammar {was}"
        with s.setup("the account's choice"):
            f = Page(s)
            f.put(on=True, lang="en-GB", **({} if was is None else {"grammar": was}))
            f.open()
        f.settings()
        uk, us = names(f)
        s.click_text("spell:on")
        f.kept(f"{say}: turned off, the rest as it was", on=False, lang="en-GB", grammar=want)
        s.click_text("spell:on")
        f.kept(f"{say}: on again", on=True, lang="en-GB", grammar=want)
        f.language(us)
        f.kept(f"{say}: another language", on=True, lang="en-US", grammar=want)


def follows(s):
    with s.setup("the account's choice"):
        f = Page(s)
        f.put(on=True, lang="en-GB", grammar=False)
        f.open()
    f.settings()
    _, us = names(f)
    f.language(us)
    check("follows: the new language works at once", s.wait_for(lambda: f.started() == {"on": True, "lang": "en-US"}, 15, 0.2), f.started())
    s.click_text("spell:on")
    f.kept("follows: off is kept", on=False, lang="en-US", grammar=False)
    check("follows: off leaves this page's checker on, as the window says", f.started() == {"on": True, "lang": "en-US"}, f.started())
    s.shot("card639d-off")
    f.open()
    check("follows: the next opening starts without it", f.started() == {"on": False, "lang": "en-US"}, f.started())
    f.settings()
    s.click_text("spell:on")
    check("follows: on works at once", s.wait_for(lambda: f.started() == {"on": True, "lang": "en-US"}, 15, 0.2), f.started())


def tab(s):
    with s.setup("open in this tab"):
        f = Page(s)
        f.put(on=True, lang="en-GB", grammar=False)
        f.open()
    f.settings()
    f.put(on=False, lang="en-GB", grammar=False)
    f.away_and_back()
    seen = s.wait_for(lambda: s.snapshot("spelling.on") is False, 20, 0.3)
    check("tab: this page hears of it", seen, s.snapshot("spelling"))
    s.shot("card639d-other-tab")
    s.click_text("spell:on")
    f.kept("tab: a click turns it on again from there", on=True, lang="en-GB", grammar=False)


def keys(s):
    with s.setup("open with a shape picked"):
        f = Page(s)
        f.put(on=True, lang="en-GB", grammar=True)
        f.open()
        s.pg.keyboard.press("Control+a")
        time.sleep(0.5)
    shapes = lambda: json.dumps(s.snapshot("shapeDump"))  # noqa: E731
    before = shapes()
    f.settings()
    for key in ("Delete", "Control+m", "Control+d", "z"):
        s.pg.keyboard.press(key)
    time.sleep(1)
    check("keys: the slide is as it was", shapes() == before)
    s.pg.keyboard.press("Escape")
    check("keys: Escape closes the window", s.wait_for(lambda: not f.is_open(), 5, 0.1))
    check("keys: and does nothing to the slide", shapes() == before)


def unread(s):
    with s.setup("the account doesn't answer"):
        f = Page(s)
        f.put(on=True, lang="en-US", grammar=False)
        f.open(mute=True)
    f.settings()
    s.shot("card639d-unread")
    s.click_text("spell:on")
    time.sleep(3)
    check("unread: nothing is kept", f.account() == {"on": True, "lang": "en-US", "grammar": False}, f.account())
    f.mute = False
    f.away_and_back()
    heard = s.wait_for(lambda: s.snapshot("spelling.lang") == "en-US", 60, 0.5)
    check("unread: the page hears it later", heard, s.snapshot("spelling"))
    time.sleep(2)
    check("unread: the click isn't sent then either", f.account() == {"on": True, "lang": "en-US", "grammar": False}, f.account())
    s.click_text("spell:on")
    f.kept("unread: now it is kept, the rest as it was", on=False, lang="en-US", grammar=False)


CASES = {"grammar": grammar, "follows": follows, "tab": tab, "keys": keys, "unread": unread}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--only", default=",".join(CASES))
    o = ap.parse_args()
    for case in o.only.split(","):
        with Session(o.browser, testn=o.testn, outdir="shots") as s:
            with s.setup("sign in"):
                s.sign_in("ada", "adapassword")
            try:
                CASES[case](s)
            except Exception as e:  # one case must not hide the others
                s.shot(f"card639d-{case}-FAILED")
                check(f"{case}: finished", False, repr(e))
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
