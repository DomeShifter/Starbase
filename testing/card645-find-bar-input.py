#!/usr/bin/env python3
"""Card 645: the Find bar of Sheets with real keys and clicks. ada's new spreadsheet: A1 "cat", A2 "a cat", A3 "bird", B5 "cat", B7 "bird".
 1. A3 selected, Ctrl+F, Enter: it searches the selected word, so B7 is next.
 2. Ctrl+F, "cat", then Enter and a letter right after each other: the letter goes in the box, no cell changes.
 3. Escape and "x" right after each other: "x" is typed in the match that was shown.
 4. F3 on the page opens the bar with the last words and goes to a match.
 5. Ctrl+H, cat, Tab, dog, Replace: one cell; Ctrl+Z there brings it back.
 6. Another cell selected, then Replace: nothing changes, it only shows a match. Enter in "Replace with" changes nothing.
 7. A half-typed "my cat" and Replace all: that one is changed too.
Pictures: 1440, 1200, 900 and 480 wide, light and dark, after a Replace all that left some alone.
Run: starbase-browser-kit run JOB testing/card645-find-bar-input.py [firefox]"""
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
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
    for theme in ("light", "dark"):
        pictures(browser, base, theme)
    return wrong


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


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
