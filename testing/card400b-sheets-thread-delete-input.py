#!/usr/bin/env python3
# Last updated: 2026-12-21T22:06:26Z
"""Card 400 (part b): every path that deletes a comment thread asks the thread card's Delete rule (GridCraft's
Session::thread_rule, set by web.rs). In the browser the signed-in person can edit (Sheets has no "Can comment"
session yet, so a REFUSAL cannot be reached here: the app kittests notes::comments::thread_delete_tests cover it).
This checks the rule, running in wasm with the real account, still lets an editor delete by each path, that Undo
(real Ctrl+Z) brings the thread back, and that a move (deleting the row above) keeps the thread.
setup (hook, the same engine commands the unit tests ran): a new blank sheet; B1:B3 = x, x, y; B2 = Maya's thread
with Sam's reply.
smoke: click into the grid (A1 no longer active), type "hello" + Enter (an edit is made), wheel-scroll down and up.
main path: for Delete Comment, Clear All, Clear Comments and Notes, delete row 2, delete column B, Remove
Duplicates: the path runs with no refusal and B2's thread is gone (positive control: it was there just before),
then Ctrl+Z -> the same thread is back on B2. Then delete row 1 -> the thread is on B1, unchanged.
Run: starbase-browser-kit run JOB testing/card400b-sheets-thread-delete-input.py [firefox]"""
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}

# (what, engine command, params): the commands the ribbon, keytip, Comments pane, card and menus run.
PATHS = [
    ("Delete Comment", "review.deleteComment", {"cell": "B2"}),
    ("Clear All", "edit.clearAll", {"range": "A1:C3"}),
    ("Clear Comments and Notes", "edit.clearComments", {"range": "B2"}),
    ("delete row 2", "home.deleteRows", {"rows": "2:2"}),
    ("delete column B", "home.deleteColumns", {"cols": "B:B"}),
    ("Remove Duplicates", "data.removeDuplicates", {"range": "B1:B3", "header": False}),
]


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

        def tried(cmd, **params):
            """None when the command ran, else the refusal (s.hook asserts on an error answer)."""
            try:
                s.hook(cmd, **params)
                return None
            except AssertionError as e:
                return str(e) or "refused"

        def at(a):
            s.hook("selection.set", range=a)
            s.wait_for(lambda: s.snapshot("active") == a, secs=5)
            return cell()

        with s.setup():
            s.sign_in("ada")
            s.open("sheets")
            s.need(s.wait_for(lambda: s.snapshot("active"), secs=30), "a sheet is open")
            for c, v in (("B1", "x"), ("B2", "x"), ("B3", "y")):
                s.hook("cell.set", cell=c, input=v)
            s.hook("review.newComment", cell="B2", text=f"is 148 right? {browser} {int(time.time())}", author="Maya Lee (maya)")
            s.hook("review.replyComment", cell="B2", text="yes", author="Sam Ode (sam)")
            thread = at("B2").get("comment")
            s.need(thread and thread.get("replies"), "B2 holds the thread with its reply", thread)

        # Smoke: click into the grid, type, wheel.
        s.click_xy(700, 500)
        ok("smoke: click selects a cell", s.wait_for(lambda: s.snapshot("active") not in (None, "A1", "B2"), secs=6), s.snapshot("active"))
        s.pg.keyboard.type("hello", delay=40)
        s.pg.keyboard.press("Enter")
        s.key("Up")
        ok("smoke: typing writes the cell", s.wait_for(lambda: cell().get("input") == "hello", secs=6), cell())
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.pg.mouse.wheel(0, -400)

        for what, cmd, params in PATHS:
            ok(f"{what}: B2 holds the thread before", at("B2").get("comment") == thread, cell())
            r = tried(cmd, **params)
            ok(f"{what}: runs with no refusal", r is None, r)
            ok(f"{what}: the thread is gone", s.wait_for(lambda: at("B2").get("comment") != thread, secs=6), cell())
            s.click_xy(700, 500)
            s.key("ctrl+z", settle=1.5)
            ok(f"{what}: Ctrl+Z brings the thread back", s.wait_for(lambda: at("B2").get("comment") == thread, secs=6), cell())
        s.shot(f"{browser}-c400b-after-undo")

        # A move is no delete: deleting row 1 carries the thread up to B1, unchanged.
        r = tried("home.deleteRows", rows="1:1")
        ok("move: deleting the row above runs", r is None, r)
        ok("move: the thread is on B1, unchanged", s.wait_for(lambda: at("B1").get("comment") == thread, secs=6), cell())
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
