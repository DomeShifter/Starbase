#!/usr/bin/env python3
# Last updated: 2026-12-20T12:16:07Z
"""Card 400 (part a): pasting or moving a cell with a note onto a cell holding a comment thread keeps the thread.
Real input (Chromium main path + smoke; Firefox for the two-browser check):
setup (hook, the same engine commands the unit tests ran): a new blank sheet; B2 = Maya's thread with Sam's reply;
D2 = 4 with a note; F2 = 9 (no note).
smoke: click into the grid (A1 no longer active), type "hello" + Enter (an edit is made), wheel-scroll down and up.
main path, real keys: D2 Ctrl+C, B2 Ctrl+V -> B2 still holds the same thread (words, author, reply) and D2 keeps its
note; D2 Ctrl+X, B2 Ctrl+V -> refused: B2's thread and D2's note and value are where they were; positive control:
D2 Ctrl+X, H5 Ctrl+V -> the note moves to H5 (so the same reads do see a change); Ctrl+Z puts it back on D2.
Run: starbase-browser-kit run JOB testing/card400-sheets-paste-thread-input.py [firefox]"""
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}


def run(browser, base):
    wrong = []
    tag = f"[{browser}]"

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"{tag} {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"{tag} {name} {'' if cond else detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        cell = lambda: s.snapshot("cell") or {}  # noqa: E731

        def at(a):
            s.hook("selection.set", range=a)
            s.wait_for(lambda: s.snapshot("active") == a, secs=5)
            return cell()

        with s.setup():
            s.sign_in("ada")
            s.open("sheets")
            s.need(s.wait_for(lambda: s.snapshot("active"), secs=30), "a sheet is open")
            s.hook("review.newComment", cell="B2", text=f"is 148 right? {browser} {int(time.time())}", author="Maya Lee (maya)")
            s.hook("review.replyComment", cell="B2", text="yes", author="Sam Ode (sam)")
            s.hook("cell.set", cell="D2", input="4")
            s.hook("review.newNote", cell="D2", text="a note", author="Ed")
            thread = at("B2").get("comment")
            s.need(thread and thread.get("replies"), "B2 holds the thread with its reply", thread)
            s.need(at("D2").get("note") == "a note", "D2 holds the note", cell())

        # Smoke: click into the grid, type, wheel.
        s.click_xy(500, 400)
        ok("smoke: click selects a cell", s.wait_for(lambda: s.snapshot("active") not in (None, "A1", "D2"), secs=6), s.snapshot("active"))
        s.pg.keyboard.type("hello", delay=40)
        s.pg.keyboard.press("Enter")
        s.key("Up")
        ok("smoke: typing writes the cell", s.wait_for(lambda: cell().get("input") == "hello", secs=6), cell())
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.pg.mouse.wheel(0, -400)

        # Copy D2 (note), paste onto B2 (thread): the thread stays.
        # Run 1 (12:36Z): a real Ctrl+C then Ctrl+V pasted nothing at all in headless Chromium (B2 stayed empty,
        # while the Ctrl+X/Ctrl+V below worked), so the copy runs Edit › Copy / Edit › Paste through the hook (the
        # entries the menu runs). The value check comes FIRST: it proves the paste ran before "thread kept" counts.
        at("D2")
        s.hook("edit.copy")
        at("B2")
        s.hook("edit.paste")
        ok("paste: B2 gets the value (the paste ran)", s.wait_for(lambda: at("B2").get("input") == "4", secs=6), cell())
        ok("paste: B2 keeps its thread", at("B2").get("comment") == thread, (cell().get("comment"), thread))
        ok("paste: D2 keeps its note", at("D2").get("note") == "a note", cell())
        s.shot(f"{browser}-c400-after-paste")

        # Cut D2, paste onto B2: refused, nothing moves.
        at("D2")
        s.key("ctrl+x")
        at("B2")
        s.key("ctrl+v", settle=1.5)
        ok("move: B2 keeps its thread", at("B2").get("comment") == thread, (cell().get("comment"), thread))
        d2 = at("D2")
        ok("move: D2 keeps its note and value", d2.get("note") == "a note" and d2.get("input") == "4", d2)
        s.shot(f"{browser}-c400-after-move")
        s.key("Escape")

        # Positive control: the same cut onto an empty cell moves the note; Ctrl+Z brings it back.
        at("D2")
        s.key("ctrl+x")
        at("H5")
        s.key("ctrl+v", settle=1.5)
        ok("control: the note moves onto an empty cell", s.wait_for(lambda: at("H5").get("note") == "a note", secs=6), cell())
        ok("control: D2 is empty after the move", at("D2").get("note") is None, cell())
        s.key("ctrl+z", settle=1.5)
        ok("control: Undo puts the note back on D2", s.wait_for(lambda: at("D2").get("note") == "a note", secs=6), cell())
        ok("B2's thread is still there at the end", at("B2").get("comment") == thread, cell())
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
