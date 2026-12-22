#!/usr/bin/env python3
"""Card 410: Ctrl+Alt+Y (Smart Fill) with real keys, two people (ada and bob) in one spreadsheet. Bob's page tells what
was really written, so ada's selection is never touched between two presses.
  one      one example typed, no card: the first press shows the card and writes nothing, the second fills
  closed   the card put away with Escape: the first press brings it back, Escape puts it away again with nothing
           written, then two presses fill
  changed  bob pastes another name between the two presses: the second fills the new name the card then shows
  scrolled the cell scrolled out of view: the first press brings the card back on the screen
  nothing  a cell with no pattern: the message bar says so, no card, nothing written
  off      suggestions turned off in the Tools menu: one press fills
Then the smoke part: click, type, wheel.
Run: SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card410-smart-fill-key-input.py
Exit 1 on any FAIL, 3 when the page cannot be read (script blind)."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import J, _login, _store_js, session
from starbase_ui import click_target

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
FAILS = []
NAMES = ["Ada Lovelace", "Alan Turing", "Grace Hopper", "Edsger Dijkstra"]
WORDS = "didn't see a pattern"


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, "" if ok else str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)


def invalid(why):
    print("INVALID:", why, flush=True)
    sys.exit(3)


def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            if v := fn():
                return v
        except Exception:  # the page is still loading
            pass
        time.sleep(0.2)
    return None


def state(p):
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(p, name, **params):
    return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))


def targets(p):
    return state(p).get("targets") or {}


def card(p):
    return "Accept" in targets(p)


def said(v):
    """The text on the message bar, wherever the test hook keeps it."""
    if isinstance(v, dict):
        return next((t for k, x in v.items() if (t := x if k == "toast" and isinstance(x, str) else said(x))), None)
    return None


def main():
    browser = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=browser, verify_theme=False) as s:
        def person(user, pw):
            c = s.browser.new_context(color_scheme="dark", viewport={"width": 1200, "height": 800})
            if browser == "chromium":
                c.grant_permissions(["clipboard-read", "clipboard-write"], origin=s.base)
            c.add_init_script(_store_js(True))
            _login(c, s.base, user, pw)
            return c

        ann, bob = person("ada", "adapassword"), person("bob", "bobspassword")

        def page(c, fid):
            p = c.new_page()
            s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and state(p).get("live"), 60):
                invalid(f"the file is not open and live: {str(state(p))[:300]}")
            p.mouse.click(700, 600)
            return p

        def column(p):
            """B1:B4 as bob's page has them."""
            run(p, "selection.set", range="B1:B4")
            got = dict(state(p).get("cells") or [])
            return [got.get(f"B{i}", "") for i in range(1, 5)]

        def fresh(b, at):
            """A new shared spreadsheet: the names in A, `b` in column B, ada on cell `at`."""
            for c in (ann, bob):
                for p in list(c.pages):
                    p.close()
            name = quote(s.unique("c410") + secrets.token_hex(2))
            fid = ann.request.post(s.base + f"/api/new?kind=sheet&name={name}&folder=&token=r{secrets.token_hex(5)}").json()["id"]
            r = ann.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok:
                invalid(f"sharing: {r.status}")
            pa, pb = page(ann, fid), page(bob, fid)
            cells = [(f"A{i}", n) for i, n in enumerate(NAMES, 1)] + [(f"B{i}", n) for i, n in enumerate(b, 1)]
            for c, v in cells + [("F900", "end"), ("E1", "Katherine Johnson")]:
                run(pa, "cell.set", cell=c, input=v)
            run(pa, "selection.set", range=at)
            want = b + [""] * (4 - len(b))
            if not wait(lambda: column(pb) == want):
                invalid(f"bob does not see the start: {column(pb)}")
            pa.bring_to_front()
            time.sleep(0.8)
            return pa, pb

        def press(p, k="Control+Alt+y"):
            p.bring_to_front()
            p.keyboard.press(k)
            time.sleep(0.8)

        def stays(pb, want, secs=1.5):
            time.sleep(secs)
            return column(pb) == want

        filled = ["Ada", "Alan", "Grace", "Edsger"]
        two = ["Ada", "Alan", "", ""]

        pa, pb = fresh(["Ada"], "B2")
        if state(pa).get("smartFillOff") is not False:
            invalid(f"suggestions are not on: {state(pa).get('smartFillOff')}")
        check(not card(pa), "one: no card by itself after one example")
        press(pa)
        check(card(pa), "one: the first press shows the card", sorted(targets(pa))[:60])
        check(stays(pb, ["Ada", "", "", ""]), "one: the first press writes nothing", column(pb))
        s.shot(f"{browser}-c410-first-press", page=pa)
        press(pa)
        check(wait(lambda: column(pb) == filled, 8), "one: the second press fills, bob sees it", column(pb))
        check(not card(pa), "one: the card is gone")

        pa, pb = fresh(two[:2], "B3")
        if not wait(lambda: card(pa), 8):
            invalid("no card after two examples: the Accept button cannot be read")
        press(pa, "Escape")
        check(not card(pa), "closed: Escape puts the card away")
        press(pa)
        check(card(pa), "closed: the first press brings it back")
        press(pa, "Escape")
        check(not card(pa) and stays(pb, two), "closed: Escape again, nothing written", column(pb))
        press(pa)
        check(card(pa) and stays(pb, two), "closed: back once more, still nothing written", column(pb))
        press(pa)
        check(wait(lambda: column(pb) == filled, 8), "closed: the second press fills", column(pb))

        pa, pb = fresh(two[:2], "B3")
        press(pa, "Escape")
        press(pa)
        check(card(pa), "changed: the first press shows the card")
        run(pb, "selection.set", range="E1")
        pb.bring_to_front()
        pb.keyboard.press("Control+c")
        time.sleep(0.5)
        run(pb, "selection.set", range="A3")
        pb.keyboard.press("Control+v")
        new = wait(lambda: [t for _, t in (state(pa).get("smartFill") or {}).get("cells") or []] == ["Katherine", "Edsger"], 15)
        if not new:
            invalid(f"bob's paste did not reach ada: {state(pa).get('smartFill')}")
        check(card(pa) and stays(pb, two), "changed: the card stays, nothing written", column(pb))
        press(pa)
        check(wait(lambda: column(pb) == ["Ada", "Alan", "Katherine", "Edsger"], 8), "changed: the second press fills the new name", column(pb))

        pa, pb = fresh(two[:2], "B3")
        pa.mouse.move(600, 500)
        for _ in range(6):
            pa.mouse.wheel(0, 600)
            time.sleep(0.15)
        if not wait(lambda: not card(pa), 8):
            invalid("the wheel did not scroll the card away")
        press(pa)
        check(wait(lambda: card(pa), 5) and stays(pb, two), "scrolled: the first press brings the card back, nothing written", column(pb))
        press(pa)
        check(wait(lambda: column(pb) == filled, 8), "scrolled: the second press fills", column(pb))

        pa, pb = fresh(two[:2], "D9")
        if WORDS in (said(state(pa)) or ""):
            invalid("the message is there before the key")
        press(pa)
        check(WORDS in (said(state(pa)) or "") and "message-bar" in targets(pa), "nothing: the message bar says there is no pattern", said(state(pa)))
        s.shot(f"{browser}-c410-no-pattern", page=pa)
        check(not card(pa) and stays(pb, two), "nothing: no card, nothing written", column(pb))

        pa, pb = fresh(["Ada"], "B2")

        def toggle(row):
            for label in ("Tools", "Suggestion controls", row):
                click_target(pa, label)

        toggle("Turn off Smart Fill suggestions")
        try:
            if not wait(lambda: state(pa).get("smartFillOff") is True, 8):
                invalid("the Tools menu did not turn the suggestions off")
            press(pa)
            check(wait(lambda: column(pb) == filled, 8), "off: one press fills", column(pb))
        finally:
            toggle("Turn on Smart Fill suggestions")
        check(wait(lambda: state(pa).get("smartFillOff") is False, 8), "off: turned on again")

        pa.mouse.click(700, 600)
        at = state(pa).get("active")
        check(at not in (None, "B2"), "smoke: a click selects a cell", at)
        pa.keyboard.type("hello", delay=40)
        pa.keyboard.press("Enter")
        run(pa, "selection.set", range=at)
        check(dict(state(pa).get("cells") or []).get(at) == "hello", "smoke: typing lands in the cell", state(pa).get("cells"))
        pa.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.shot(f"{browser}-c410-end", page=pa)
    print("FAIL:" if FAILS else "PASS", *FAILS, sep="\n", flush=True)
    sys.exit(1 if FAILS else 0)


main()
