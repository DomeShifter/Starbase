#!/usr/bin/env python3
"""Card 645: the Find bar of Sheets with real keys and clicks. ada's new spreadsheet: A1 "cat", A2 "a cat", A3 "bird", B5 "cat", B7 "bird".
 1. A3 selected, Ctrl+F, Enter: it searches the selected word, so B7 is next.
 2. Ctrl+F, "cat", then Enter and a letter right after each other: the letter goes in the box, no cell changes.
 3. Escape and "x" right after each other: "x" is typed in the match that was shown.
 4. F3 on the page opens the bar with the last words and goes to a match.
 5. Ctrl+H, cat, Tab, dog, Replace: one cell; Ctrl+Z there brings it back.
 6. Another cell selected, then Replace: nothing changes, it only shows a match. Enter in "Replace with" changes nothing.
 7. A half-typed "my cat" and Replace all: that one is changed too.
Then with bob in the same file (B2 = 1000, open in both browsers):
 8. "=A1*" half typed over B2, Ctrl+F, "cat", Enter, Replace all: B2 stays 1000 for bob all the time, nothing is
    replaced, the bar says "Finish the formula first."; Escape twice and it is 1000 for ada too. Before it, a
    finished formula reaches bob, so his window does show such a change.
 9. The same with words that are nowhere: the open cell never takes the keyboard back from the box.
Pictures: the two new sentences; 1440, 1200, 900 and 480 wide, light and dark, after a Replace all that left some alone.
Run: starbase-browser-kit run JOB testing/card645-find-bar-input.py [firefox]"""
import copy
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
START = {"A1": "cat", "A2": "a cat", "A3": "bird", "B5": "cat", "B7": "bird"}


def run(browser, base):
    wrong = []

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"[{browser}] {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name} | read: {detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        targets = lambda: s.snapshot("targets") or {}
        active = lambda: s.snapshot("active")

        def filled():
            """{cell: input} of A1:D12, the selection put back."""
            was = active()
            s.hook("selection.set", range="A1:D12")
            time.sleep(0.4)
            got = {c: t for c, t in (s.snapshot("cells") or []) if t != ""}
            s.hook("selection.set", range=was)
            time.sleep(0.3)
            return got

        def goes_to(name, cell):
            ok(name, s.wait_for(lambda: active() == cell, secs=4), active())

        def press(name):
            """A button of the bar; False when this version has none."""
            if name not in targets():
                return False
            s.click_text(name)
            time.sleep(0.6)
            return True

        with s.setup():
            s.sign_in("ada")
            s.open("sheets")
            s.need(s.wait_for(active, secs=30), "a sheet is open")
            for c, v in START.items():
                s.hook("cell.set", cell=c, input=v)
            s.need(filled() == START, "the cells are filled", filled())
        # Smoke: click into the grid, wheel down and up.
        s.click_xy(700, 600)
        ok("smoke: click selects a cell", s.wait_for(lambda: active() not in (None, "A1"), secs=6), active())
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.pg.mouse.wheel(0, -400)

        s.hook("selection.set", range="A3")
        s.key("ctrl+f", settle=0.6)
        s.pg.keyboard.press("Enter")
        goes_to("1. the selected word is searched", "B7")

        s.key("ctrl+f", settle=0.4)
        s.key("ctrl+a", settle=0.2)
        s.pg.keyboard.type("cat", delay=60)
        goes_to("2. typing shows the first match", "A1")
        s.pg.keyboard.press("Enter")
        s.pg.keyboard.press("s")
        time.sleep(0.8)
        ok("2. no cell changes", filled() == START, filled())
        s.key("ctrl+f", settle=0.4)
        s.pg.keyboard.press("Backspace")
        s.pg.keyboard.type("a cat", delay=60)
        goes_to("2. the words are selected again by Ctrl+F", "A2")

        s.pg.keyboard.press("Escape")
        s.pg.keyboard.press("x")
        time.sleep(0.6)
        s.pg.keyboard.press("Enter")
        time.sleep(0.6)
        ok("3. x after Escape goes in the match", filled() == {**START, "A2": "x"}, filled())
        s.hook("cell.set", cell="A2", input="a cat")

        s.hook("selection.set", range="D9")
        s.key("F3", settle=0.8)
        goes_to("4. F3 opens the bar with the last words", "A2")
        s.pg.keyboard.press("Escape")
        time.sleep(0.5)

        s.hook("selection.set", range="D9")
        s.key("ctrl+h", settle=1.0)
        s.key("ctrl+a", settle=0.2)
        s.pg.keyboard.type("cat", delay=60)
        s.pg.keyboard.press("Tab")
        time.sleep(0.2)
        s.pg.keyboard.type("dog", delay=60)
        time.sleep(0.6)
        press("find:replace")
        ok("5. Replace changes the match that is shown", filled() == {**START, "A1": "dog"}, filled())
        press("find:open-replace") and press("find:open-replace")
        s.key("ctrl+z", settle=1.0)
        ok("5. Ctrl+Z there is the page's Undo", filled() == START, filled())

        s.hook("selection.set", range="A3")
        press("find:replace")
        ok("6. after a click elsewhere Replace only shows", (filled(), active()) == (START, "B5"), (active(), filled()))
        press("find:with")
        s.pg.keyboard.press("Enter")
        s.pg.keyboard.press("Enter")
        time.sleep(0.6)
        ok("6. Enter never replaces", filled() == START, filled())

        s.click_xy(700, 600)
        time.sleep(0.4)
        at = active()
        s.pg.keyboard.type("my cat", delay=60)
        press("find:all")
        time.sleep(0.8)
        s.hook("selection.set", range=at)
        time.sleep(0.5)
        got = (s.snapshot("cell") or {}).get("input")
        ok("7. the half-typed cell is entered and replaced", got == "my dog", (at, got))
        now = filled()
        ok("7. so are the others", (now.get("A1"), now.get("A2"), now.get("B5")) == ("dog", "a dog", "dog"), now)
        s.key("Escape")
        print(f"SBK browser: {browser}", flush=True)
        with_bob(s, ok, browser)
    for theme in ("light", "dark"):
        pictures(browser, base, theme)
    return wrong


def with_bob(s, ok, browser):
    """An open formula, and a second person who must not see it as an error."""
    with s.setup():
        s.open("sheets")
        s.need(s.wait_for(lambda: s.snapshot("active"), secs=30), "a sheet is open")
        s.hook("cell.set", cell="A1", input="cat")
        s.hook("cell.set", cell="A2", input="a cat")
        s.hook("cell.set", cell="B2", input="1000")
        s.need(s.wait_for(lambda: s.snapshot("live") and s.snapshot("saveStatus") == "Saved", secs=30), "live and saved", s.snapshot("saveStatus"))
        fid = s.snapshot("fileId")
        r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data={"people": {"bob": "edit"}})
        s.need(r.ok, "shared with bob", r.status)
        ctxb = s.b.new_context(viewport={"width": 1280, "height": 800})
        r = ctxb.request.post(s.base + "/api/login", data={"username": "bob", "password": "bobspassword"})
        s.need(r.ok, "bob signs in", r.status)
        bob = copy.copy(s)
        bob.ctx, bob.pg, bob.user = ctxb, ctxb.new_page(), "bob"
        bob.open("sheets", path=f"/?file={fid}&test")
        s.need(bob.wait_for(lambda: bob.snapshot("active") and bob.snapshot("live"), secs=40), "bob has the file open")
        bob.hook("selection.set", range="B2")
        sees = lambda: (bob.snapshot("cell") or {})
        s.need(bob.wait_for(lambda: sees().get("input") == "1000", secs=20), "bob sees B2", sees())
        s.pg.bring_to_front()
    typing = lambda: (s.snapshot("typing") or {}).get("text")
    active = lambda: s.snapshot("active")

    def on_b2(text):
        """`text` typed over B2 with real keys."""
        s.click_xy(700, 600)
        s.hook("selection.set", range="B2")
        s.need(s.wait_for(lambda: active() == "B2", secs=5), "B2 is selected", active())
        s.pg.keyboard.type(text, delay=60)
        time.sleep(0.3)

    # The same reading does see a change of ada's.
    on_b2("=500*2")
    s.pg.keyboard.press("Enter")
    ok("8. bob's window shows a finished formula", bob.wait_for(lambda: sees().get("input") == "=500*2", secs=15), sees())
    s.hook("cell.set", cell="B2", input="1000")
    s.need(bob.wait_for(lambda: sees().get("input") == "1000", secs=15), "B2 is 1000 again", sees())

    on_b2("=A1*")
    s.need(typing() == "=A1*", "the formula is being typed", typing())
    s.key("ctrl+h", settle=0.8)
    s.key("ctrl+a", settle=0.2)
    s.pg.keyboard.type("cat", delay=60)
    seen, end = set(), time.time() + 4
    while time.time() < end:
        seen.add(sees().get("input"))
        time.sleep(0.2)
    ok("8. typing in the box leaves the formula open, bob sees 1000", (typing(), active(), seen) == ("=A1*", "B2", {"1000"}), (typing(), active(), seen))
    targets = lambda: s.snapshot("targets") or {}
    for how in ("Enter", "F3", "find:next", "find:replace", "find:all"):
        if ":" in how:
            if how not in targets():
                continue
            s.click_text(how)
        else:
            s.pg.keyboard.press(how)
        time.sleep(1.5)
        got = (typing(), active(), sees().get("input"))
        ok(f"8. so does {how}", got == ("=A1*", "B2", "1000"), got)
    s.shot(f"{browser}-bar-formula-first")
    s.pg.keyboard.press("Escape")
    time.sleep(0.6)
    ok("8. the first Escape closes the bar only", (typing(), "find:box" in targets()) == ("=A1*", False), typing())
    s.pg.keyboard.press("Escape")
    time.sleep(1.0)
    here = (s.snapshot("cell") or {}).get("input")
    ok("8. the second cancels the formula", (typing(), active(), here, sees().get("input")) == (None, "B2", "1000", "1000"), (typing(), active(), here, sees()))

    for start in ("=A1*", "half"):
        on_b2(start)
        s.pg.keyboard.press("Control+f")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type("nowhere at all", delay=25)
        time.sleep(1.5)
        s.pg.keyboard.type(" z", delay=60)
        time.sleep(0.4)
        s.key("ctrl+a", settle=0.3)
        s.pg.keyboard.type("cat", delay=60)
        time.sleep(0.6)
        ok(f"9. '{start}' is open, the box keeps the keyboard", (typing(), active()) == (start, "B2"), (typing(), active()))
        s.pg.keyboard.press("Escape")
        time.sleep(0.5)
        s.pg.keyboard.press("Escape")
        time.sleep(0.8)
        got = (typing(), (s.snapshot("cell") or {}).get("input"), sees().get("input"))
        ok(f"9. '{start}': Escape gives B2 back", got == (None, "1000", "1000"), got)
    got = [(who.hook("selection.set", range="A1"), time.sleep(0.6), (who.snapshot("cell") or {}).get("input"))[2] for who in (s, bob)]
    ok("8. nothing was replaced", got == ["cat", "cat"], got)


def pictures(browser, base, theme):
    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme=theme) as s:
        s.pg.set_viewport_size({"width": 1440, "height": 800})
        s.sign_in("ada")
        s.open("sheets")
        s.need(s.wait_for(lambda: s.snapshot("active"), secs=30), "a sheet is open")
        s.hook("range.setValues", range="A1", values=[["item 5"]] * 12)
        for c, v, code in (("B1", 5, "£0"), ("B2", 5.123, "0"), ("B3", 5.25, "0"), ("B4", 46157, "d mmm yyyy")):
            s.hook("range.setValues", range=c, values=[[v]])
            s.hook("home.numberFormat", range=c, code=code)
        s.hook("cell.set", cell="B5", input="=5*1")
        s.hook("selection.set", range="D9")
        s.click_xy(700, 600)
        s.key("ctrl+f", settle=0.8)
        s.pg.keyboard.type("5", delay=60)
        time.sleep(0.6)
        s.shot(f"{browser}-bar-find-1440-{theme}")
        s.key("ctrl+h", settle=0.8)
        if "find:with" not in (s.snapshot("targets") or {}):
            return
        s.click_text("find:with")
        s.pg.keyboard.type("6", delay=60)
        if "find:options" in (s.snapshot("targets") or {}):
            s.click_text("find:options")
        s.click_text("find:all")
        for width in (1440, 1200, 900, 480):
            s.pg.set_viewport_size({"width": width, "height": 800})
            time.sleep(1.0)
            s.shot(f"{browser}-bar-all-{width}-{theme}")
        # The new sentences: none here but elsewhere, and an open formula.
        s.pg.set_viewport_size({"width": 1440, "height": 800})
        s.hook("home.insertSheet")
        time.sleep(0.6)
        s.click_xy(700, 600)
        s.key("ctrl+f", settle=0.8)
        s.key("ctrl+a", settle=0.2)
        s.pg.keyboard.type("item", delay=60)
        for width in (1440, 480):
            s.pg.set_viewport_size({"width": width, "height": 800})
            time.sleep(1.0)
            s.shot(f"{browser}-bar-none-here-{width}-{theme}")
        s.pg.set_viewport_size({"width": 1440, "height": 800})
        s.click_text("find:close")
        s.hook("cell.set", cell="A1", input="an item")
        s.click_xy(700, 600)
        s.pg.keyboard.type("=A1*", delay=60)
        s.key("ctrl+f", settle=0.8)
        s.key("ctrl+a", settle=0.2)
        s.pg.keyboard.type("item", delay=60)
        s.pg.keyboard.press("Enter")
        for width in (1440, 480):
            s.pg.set_viewport_size({"width": width, "height": 800})
            time.sleep(1.0)
            s.shot(f"{browser}-bar-formula-{width}-{theme}")


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
