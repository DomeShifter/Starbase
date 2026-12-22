#!/usr/bin/env python3
"""Cards 413 and 414: merging cells and splitting text to columns lose nothing unasked, with two people in the file.
Real input (Chromium main path + smoke; Firefox for the two-browser check).
setup: ada's new spreadsheet, shared with bob, open in both browsers; cells are written through the test hook.
smoke: click into the grid, type "hello" + Enter, wheel down and up.
main path, real clicks and keys in ada's window (every result is read in bob's window too):
 1. A1:B2 filled, Alt+/ "Merge all" Enter -> question; Cancel -> nothing changed; again, Merge -> only A1's value; Ctrl+Z -> all back.
 2. only D2 filled (with a note), D1:D2 selected, Alt+/ "Merge all" -> no question, value and note in D1; Ctrl+Z -> back in D2.
 3. Format > Merge cells > Merge vertically asks the same question; Escape closes it and nothing changed.
 4. F1 a formula, F2 text with a tab, G2 filled: Data > Split text to columns -> question; Split -> F2/G2 split, F1 still the
    formula, a message (Close); Ctrl+Z -> all back, G2's note too.
Run: starbase-browser-kit run JOB testing/card413-sheets-merge-split-input.py [firefox]"""
import copy
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}


def run(browser, base):
    wrong = []

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"[{browser}] {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name} {'' if cond else detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})

        def select(who, a, active):
            who.hook("selection.set", range=a)
            who.wait_for(lambda: who.snapshot("active") == active, secs=5)

        def filled(who, a):
            """{cell: input} of the filled cells of a range, read in that person's window."""
            select(who, a, a.split(":")[0])
            return {c: t for c, t in (who.snapshot("cells") or []) if t != ""}

        def both(name, a, want):
            """The range holds `want` in ada's window and, once it has arrived, in bob's."""
            for who, label in ((s, "ada"), (bob, "bob")):
                ok(f"{name} ({label})", who.wait_for(lambda: filled(who, a) == want, secs=10), filled(who, a))

        def note(who, a):
            select(who, a, a)
            return (who.snapshot("cell") or {}).get("note")

        def shown(button):
            return button in (s.snapshot("targets") or {})

        def search(text):
            s.key("alt+slash")
            s.need(s.wait_for(lambda: shown("cmdsearch:box"), secs=6), "Search the menus opens")
            s.pg.keyboard.type(text, delay=40)
            time.sleep(0.5)
            s.key("Return", settle=1.2)

        def undo():
            s.key("ctrl+z", settle=1.5)

        with s.setup():
            s.sign_in("ada")
            s.open("sheets")
            s.need(s.wait_for(lambda: s.snapshot("active"), secs=30), "a sheet is open")
            block = {"A1": "one", "B1": "two", "A2": "three", "B2": "four"}
            for c, t in block.items():
                s.hook("cell.set", cell=c, input=t)
            s.hook("cell.set", cell="D2", input="lone")
            s.hook("review.newNote", cell="D2", text="its note", author="Ada")
            s.hook("cell.set", cell="F1", input="=1/3")
            s.hook("range.setValues", range="F2", values=[["x\ty"]], parse=False)
            s.hook("cell.set", cell="G2", input="mine")
            s.hook("review.newNote", cell="G2", text="G note", author="Ada")
            s.hook("cell.set", cell="H1", input="kept")
            s.hook("review.newNote", cell="H2", text="H note", author="Ada")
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
            s.need(bob.wait_for(lambda: filled(bob, "A1:B2") == block, secs=30), "bob sees the cells", filled(bob, "A1:B2"))
            s.need(filled(s, "F1:G2") == {"F1": "=1/3", "F2": "x\ty", "G2": "mine"}, "the split's cells", filled(s, "F1:G2"))
            s.pg.bring_to_front()

        # Smoke: click into the grid, type, wheel.
        s.click_xy(700, 600)
        ok("smoke: click selects a cell", s.wait_for(lambda: s.snapshot("active") not in (None, "A1", "F2"), secs=6), s.snapshot("active"))
        s.pg.keyboard.type("hello", delay=60)
        s.pg.keyboard.press("Enter")
        s.key("Up")
        ok("smoke: typing writes the cell", s.wait_for(lambda: (s.snapshot("cell") or {}).get("input") == "hello", secs=6), s.snapshot("cell"))
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.pg.mouse.wheel(0, -400)

        # 1. Merge all from Search the menus asks; Cancel; Merge; Undo.
        select(s, "A1:B2", "A1")
        search("Merge all")
        ok("search: the question is shown", s.wait_for(lambda: shown("Merge") and shown("Cancel"), secs=6), s.snapshot("cmdsearch"))
        s.shot(f"{browser}-c413-question")
        s.click("Cancel")
        both("search, Cancel: nothing changed", "A1:B2", block)
        select(s, "A1:B2", "A1")
        search("Merge all")
        s.click("Merge")
        both("search, Merge: the first value is kept", "A1:B2", {"A1": "one"})
        undo()
        both("search, Undo: everything is back", "A1:B2", block)

        # 2. A lone value below an empty cell is kept, without a question.
        select(s, "D1:D2", "D1")
        search("Merge all")
        ok("lone value: no question", not shown("Merge"))
        both("lone value: kept", "D1:D2", {"D1": "lone"})
        ok("lone value: its note came along", note(s, "D1") == "its note", note(s, "D1"))
        undo()
        both("lone value, Undo: back where it was", "D1:D2", {"D2": "lone"})
        ok("lone value, Undo: the note too", note(bob, "D2") == "its note", note(bob, "D2"))
        s.pg.bring_to_front()

        # 3. The Format menu asks the same; Escape is no.
        select(s, "A1:B2", "A1")
        s.click("menu:Format")
        # The sub-menu opens as the pointer arrives and stays open on the click, so the click itself changes nothing.
        s.click("submenu:Merge cells", expect=lambda: shown("Merge vertically"))
        s.click("Merge vertically")
        ok("menu: the question is shown", s.wait_for(lambda: shown("Merge") and shown("Cancel"), secs=6))
        s.key("Escape")
        ok("menu, Escape: the question is gone", s.wait_for(lambda: not shown("Cancel"), secs=6))
        both("menu, Escape: nothing changed", "A1:B2", block)

        # 3b. A comment that would be hidden is asked about too, though no value would go.
        select(s, "H1:H2", "H1")
        search("Merge all")
        ok("comment: the question is shown", s.wait_for(lambda: shown("Merge") and shown("Cancel"), secs=6))
        s.shot(f"{browser}-c413-comment")
        s.click("Cancel")
        both("comment, Cancel: nothing changed", "H1:H2", {"H1": "kept"})
        ok("comment, Cancel: the comment is there", note(bob, "H2") == "H note", note(bob, "H2"))
        s.pg.bring_to_front()

        # 4. Split text to columns.
        split = {"F1": "=1/3", "F2": "x\ty", "G2": "mine"}
        select(s, "F1:F2", "F1")
        s.click("menu:Data")
        s.click("Split text to columns")
        ok("split: the question is shown", s.wait_for(lambda: shown("Split") and shown("Cancel"), secs=6))
        s.shot(f"{browser}-c414-question")
        s.click("Cancel")
        both("split, Cancel: nothing changed", "F1:G2", split)
        select(s, "F1:F2", "F1")
        s.click("menu:Data")
        s.click("Split text to columns")
        s.click("Split")
        ok("split: it says what was left", s.wait_for(lambda: shown("Close"), secs=6))
        s.shot(f"{browser}-c414-message")
        s.click("Close")
        both("split: the formula is still a formula", "F1:G2", {"F1": "=1/3", "F2": "x", "G2": "y"})
        undo()
        both("split, Undo: everything is back", "F1:G2", split)
        ok("split, Undo: G2's note is there", note(bob, "G2") == "G note", note(bob, "G2"))
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
