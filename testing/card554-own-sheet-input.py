#!/usr/bin/env python3
"""Card 554: a comment, a note and the panel for allowed values stay with the sheet they were opened on.
Real mouse and keys, Chromium and Firefox. Every case starts with a new spreadsheet: the first sheet in front, and
`Two` with a note on D3 ("precious") and a number rule on B2:B9.
comment: written on D3 of the first sheet, click tab Two (box gone, Two's note there), back (box there with its
  text), button Comment -> it lands on the first sheet; the same after a reload.
note: written on D3, scrolled out of view, click tab Two, click a cell -> on the first sheet, Two unchanged, also
  after a reload.
panel: a drop-down typed for B2:B9, click tab Two -> the panel is not there and Two's rule stays; back -> it is there
  again and typing goes on in it.
closing: with everything saved the page asks nothing; with a comment typed (also while it waits) it asks.
Run: starbase-browser-kit run JOB testing/card554-own-sheet-input.py [firefox]"""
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

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})

        def sheet(n):
            s.hook("sheet.activate", sheet=n)
            time.sleep(0.4)

        def cell(n, at):
            sheet(n)
            s.hook("selection.set", range=at)
            s.wait_for(lambda: s.snapshot("active") == at, secs=5)
            return s.snapshot("cell") or {}

        note = lambda n: cell(n, "D3").get("note")  # noqa: E731
        remark = lambda n: (cell(n, "D3").get("comment") or {}).get("text")  # noqa: E731
        targets = lambda: s.snapshot("targets") or {}  # noqa: E731

        def tab(n):
            s.click_xy(*targets()["tab:" + n])
            ok(f"tab {n} is in front", s.wait_for(lambda: s.snapshot("sheet") == n, secs=5), s.snapshot("sheet"))

        def new_file():
            s.open("sheets")
            s.need(s.wait_for(lambda: s.snapshot("sheets"), secs=60), "a sheet is open")
            time.sleep(2)
            s.hook("home.insertSheet", name="Two")
            sheet("Two")
            s.hook("review.newNote", cell="D3", text="precious")
            s.hook("data.validation", range="B2:B9", type="decimal", operator="greaterThan", formula1="77")
            first = s.snapshot("sheets")[0]
            first = first["name"] if isinstance(first, dict) else first
            s.need(note("Two") == "precious", "Two has its note", s.snapshot("cell"))
            s.need(cell("Two", "B3").get("validation"), "Two has its rule", s.snapshot("cell"))
            cell(first, "D3")
            return first

        def reload():
            time.sleep(5)
            fid = s.snapshot("fileId")
            s.open("sheets", path=f"/?file={fid}&test")
            s.need(s.wait_for(lambda: s.snapshot("sheets"), secs=60), "the file is open again")
            time.sleep(3)

        with s.setup():
            s.sign_in("ada")

        # A comment.
        with s.setup():
            first = new_file()
        asks = lambda: s.pg.evaluate("""() => { const e = document.createEvent('BeforeUnloadEvent');
            e.initEvent('beforeunload', false, true); return !window.dispatchEvent(e); }""")  # noqa: E731
        s.need(s.wait_for(lambda: not asks(), secs=30), "everything is saved")
        s.key("ctrl+alt+m")
        s.need(s.wait_for(lambda: "Cancel" in targets(), secs=5), "the comment box is open", sorted(targets())[:40])
        s.pg.keyboard.type("remark for one", delay=40)
        s.need(s.wait_for(lambda: "Comment" in targets(), secs=5), "the comment can be sent", sorted(targets())[:40])
        ok("closing: asks while a comment is typed", asks())
        tab("Two")
        ok("closing: asks while the comment waits", asks())
        ok("comment: the box is not on Two", "Comment" not in targets())
        s.shot(f"{browser}-c554-comment-on-two")
        if "Comment" in targets():  # before card 554
            s.click_xy(*targets()["Comment"])
        else:
            tab(first)
            ok("comment: the box is there again", s.wait_for(lambda: "Comment" in targets(), secs=5))
            s.shot(f"{browser}-c554-comment-back")
            s.click_xy(*targets()["Comment"])
        time.sleep(1)
        for when in ("", " after a reload"):
            ok("comment: it is on its own sheet" + when, remark(first) == "remark for one", s.snapshot("cell"))
            ok("comment: Two keeps its note" + when, note("Two") == "precious" and not remark("Two"), s.snapshot("cell"))
            if not when:
                reload()

        # A note scrolled out of view.
        with s.setup():
            first = new_file()
        s.key("shift+F2")
        time.sleep(0.6)
        s.pg.keyboard.type("mine", delay=40)
        s.pg.mouse.move(700, 500)
        for _ in range(12):
            s.pg.mouse.wheel(0, 200)
            time.sleep(0.1)
        time.sleep(1)
        s.shot(f"{browser}-c554-note-scrolled")
        tab("Two")
        s.click_xy(700, 500)
        for when in ("", " after a reload"):
            ok("note: it is on its own sheet" + when, note(first) == "mine", s.snapshot("cell"))
            ok("note: Two keeps its note" + when, note("Two") == "precious", s.snapshot("cell"))
            if not when:
                reload()

        # The panel for allowed values.
        with s.setup():
            first = new_file()
            two = cell("Two", "B3").get("validation")
            sheet(first)
            s.hook("selection.set", range="B2:B9")
            s.hook("panel:dropdown")
            s.need(s.wait_for(lambda: "dv:item:0" in targets(), secs=8), "the panel is open", sorted(targets())[:40])
        s.click_xy(*targets()["dv:item:0"])
        s.pg.keyboard.type("Yes", delay=60)
        # Two items: a list of one word is read as a formula, and the hook then shows no items.
        s.click_xy(*targets()["dv:item:1"])
        s.pg.keyboard.type("No", delay=60)
        time.sleep(0.6)
        tab("Two")
        ok("panel: it is not on Two", "dv:item:0" not in targets())
        s.shot(f"{browser}-c554-panel-on-two")
        if "dv:item:0" in targets():  # before card 554
            s.click_xy(*targets()["dv:item:0"])
            s.pg.keyboard.type("x", delay=60)
            time.sleep(1)
        else:
            tab(first)
            ok("panel: it is there again", s.wait_for(lambda: "dv:item:0" in targets(), secs=5))
            s.click_xy(*targets()["dv:item:0"])
            s.key("End")
            s.pg.keyboard.type("terday", delay=60)
            time.sleep(1)
            ok("panel: typing goes on in it", (cell(first, "B3").get("validation") or {}).get("items") == ["Yesterday", "No"], s.snapshot("cell"))
            s.shot(f"{browser}-c554-panel-back")
        ok("panel: Two keeps its rule", cell("Two", "B3").get("validation") == two, (s.snapshot("cell"), two))
        ok("panel: the first sheet keeps the drop-down", cell(first, "B3").get("validation") not in (None, two), s.snapshot("cell"))
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
