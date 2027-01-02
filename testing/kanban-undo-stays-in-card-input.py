#!/usr/bin/env python3
"""Kanban: Ctrl+Z in a box of a card only takes back what was typed in that box, in that card, since it was opened.

Every card uses the same boxes, so the undo steps of the card opened before must be gone. Real keys; each box is tried
at once and after one letter, and what the server has is read too. Also: another board, a checklist line that moved up,
a column's name, somebody else's newer text, and that undo within one card still works.

Run:  kanban-undo-stays-in-card-input.py --testn N [--browser chromium|firefox]
"""
import argparse
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

# A new undo step is made once the text was left alone for a second.
STEP = 1500


def card(word):
    return {"title": f"{word} title", "number": None, "description": f"{word} notes", "label": f"{word} label", "due": f"{word} due",
            "checklist": [[False, f"{word} first"], [False, f"{word} second"]]}


BOXES = {
    "title": lambda c: c["title"],
    "label": lambda c: c["label"],
    "due": lambda c: c["due"],
    # The page shows a line as done + text, the file as a pair.
    "checklist:0": lambda c: (lambda line: line["text"] if isinstance(line, dict) else line[1])(c["checklist"][0]),
    "description": lambda c: c["description"],
}


def check(browser, testn):
    bad = []

    def rec(what, ok, seen=""):
        print(f"{'PASS' if ok else 'FAIL'} {browser}: {what} {seen}", flush=True)
        if not ok:
            bad.append(what)

    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in()
        files = f"{s.base}/api/files"

        def new_board(cards):
            name = f"Undo-{uuid4().hex[:6]}"
            made = s.pg.request.post(f"{s.base}/api/new?kind=board&name={name}&folder=&token=un{uuid4().hex[:10]}")
            assert made.status == 201, (made.status, made.text()[:200])
            fid = made.json()["id"]
            put(fid, lambda b: b["columns"][0].update(cards=cards))
            return fid

        def put(fid, change):
            version = next(r for r in s.pg.request.get(files).json()["files"] if r["id"] == fid)["version"]
            data = s.pg.request.get(f"{files}/{fid}").json()
            change(data)
            r = s.pg.request.put(f"{files}/{fid}", data=data, headers={"If-Match": version})
            assert r.ok, (r.status, r.text()[:200])

        stored = lambda fid, i: s.pg.request.get(f"{files}/{fid}").json()["columns"][0]["cards"][i]
        kanban = lambda key: s.snapshot(f"home.kanban.{key}")
        now = lambda box: BOXES[box](kanban("cardEdit"))
        target = lambda box: f"kanban:{box}" if ":" in box else f"kanban:card-{box}"

        def load(fid):
            s.open("drive", path=f"/?test=&board={fid}")
            s.need_text("kanban:card:0:0", 60)

        def make_in_page(cards):
            """New > New Kanban board: the board opens in this same page (a double-click in Drive opens a tab of its own)."""
            name = f"Undo-{uuid4().hex[:6]}"
            s.click_text("New")
            s.click_text("New Kanban board")
            s.click_text("new:name")
            s.pg.keyboard.press("Control+a")
            s.pg.keyboard.type(name)
            s.click_text("new:create")
            s.need_text("kanban:save:saved", 30)
            fid = next(r for r in s.pg.request.get(files).json()["files"] if r["name"] == name + ".kanban")["id"]
            put(fid, lambda b: b["columns"][0].update(cards=cards))
            s.need_text("kanban:card:0:0", 60)
            return fid

        def open_card(i):
            s.click_text(f"kanban:expand:0:{i}")
            assert s.wait_for(lambda: kanban("cardDialog"), 10), "the card did not open"
            s.pg.wait_for_timeout(300)

        def done():
            s.click_text("kanban:card-done")
            assert s.wait_for(lambda: not kanban("cardDialog"), 10), "the card did not close"

        def into(box):
            s.click_text(target(box))
            s.pg.wait_for_timeout(300)
            s.pg.keyboard.press("End")
            s.pg.wait_for_timeout(200)

        def undo(times=1):
            for _ in range(times):
                s.pg.keyboard.press("Control+z")
                s.pg.wait_for_timeout(250)

        def change(box, text):
            into(box)
            s.pg.keyboard.type(text)
            s.pg.wait_for_timeout(STEP)

        def saved(fid, i, box, want):
            """Waits for the board's own save, then compares what the server has."""
            s.pg.wait_for_timeout(2500)
            s.wait_for(lambda: BOXES[box](stored(fid, i)) == want, 15)
            got = BOXES[box](stored(fid, i))
            return got == want, repr(got)

        for box, read in BOXES.items():
            fid = new_board([card("Alpha"), card("Beta")])
            own = read(card("Beta"))
            load(fid)
            open_card(0)
            change(box, " one")
            rec(f"{box}: typed in the first card", now(box) == read(card("Alpha")) + " one", repr(now(box)))
            undo()
            rec(f"{box}: undo in the same card", now(box) == read(card("Alpha")), repr(now(box)))
            change(box, " two")
            done()
            open_card(1)
            into(box)
            undo(3)
            rec(f"{box}: undo at once in the next card", now(box) == own, repr(now(box)))
            s.shot(f"{browser}-{box.replace(':', '-')}")
            done()
            rec(f"{box}: and saved", *saved(fid, 1, box, own))
            load(fid)
            open_card(0)
            change(box, " three")
            done()
            open_card(1)
            own = now(box)
            into(box)
            s.pg.keyboard.type("x")
            s.pg.wait_for_timeout(200)
            undo(3)
            rec(f"{box}: undo after one letter in the next card", now(box) == own, repr(now(box)))
            done()
            rec(f"{box}: and saved after one letter", *saved(fid, 1, box, own))

        # The same title in both cards: nothing about the text tells them apart.
        fid = new_board([card("Alpha"), {**card("Beta"), "title": "Alpha title one"}])
        load(fid)
        open_card(0)
        change("title", " one")
        done()
        open_card(1)
        into("title")
        undo(3)
        rec("title: two cards with the same title", now("title") == "Alpha title one", repr(now("title")))
        done()

        # Another board, in the same page.
        s.open("drive")
        make_in_page([card("Alpha")])
        open_card(0)
        change("title", " four")
        done()
        s.wait_for(lambda: not kanban("dirty"), 15)
        s.pg.go_back()
        s.need_text("New", 30)
        other = make_in_page([card("Gamma")])
        open_card(0)
        rec("another board is open", now("title") == "Gamma title", repr(now("title")))
        into("title")
        undo(3)
        rec("title: undo on another board", now("title") == "Gamma title", repr(now("title")))
        done()
        rec("title: and saved on another board", *saved(other, 0, "title", "Gamma title"))

        # A line that moved up after the one above it was removed.
        fid = new_board([card("Alpha")])
        load(fid)
        open_card(0)
        change("checklist:0", " one")
        s.click_text("kanban:checklist-remove:0")
        s.wait_for(lambda: now("checklist:0") == "Alpha second", 5)
        into("checklist:0")
        undo(3)
        rec("checklist: undo in a line that moved up", now("checklist:0") == "Alpha second", repr(now("checklist:0")))
        done()

        # Somebody else's newer text comes into the open card with this person's next save.
        for box in ("title", "description"):
            fid = new_board([card("Alpha")])
            theirs = f"Somebody {box}"
            load(fid)
            open_card(0)
            mine = now(box) + " one"
            change(box, " one")
            rec(f"{box}: saved while the card is open", *saved(fid, 0, box, mine))
            s.wait_for(lambda: kanban("cardSave") == "All changes saved", 15)
            put(fid, lambda b: b["columns"][0]["cards"][0].update({box: theirs}))
            change("label", " more")
            arrived = s.wait_for(lambda: now(box) == theirs, 40)
            rec(f"{box}: somebody else's text arrives", bool(arrived), repr(now(box)))
            s.wait_for(lambda: kanban("cardSave") == "All changes saved", 15)
            into(box)
            undo(3)
            rec(f"{box}: undo keeps somebody else's text", now(box) == theirs, repr(now(box)))
            rec(f"{box}: and saved with somebody else's text", *saved(fid, 0, box, theirs))
            done()

        # The name of a column has one box for all columns too.
        fid = new_board([card("Alpha")])
        load(fid)
        columns = lambda: [c["name"] for c in s.pg.request.get(f"{files}/{fid}").json()["columns"]]
        was = columns()
        s.click_text("kanban:column-edit:0")
        s.need_text("kanban:column-name")
        s.click_text("kanban:column-name")
        s.pg.keyboard.press("End")
        s.pg.wait_for_timeout(300)
        s.pg.keyboard.type(" one")
        s.pg.wait_for_timeout(STEP)
        s.click_text("kanban:column-apply")
        s.pg.wait_for_timeout(800)
        s.click_text("kanban:column-edit:1")
        s.need_text("kanban:column-name")
        s.click_text("kanban:column-name")
        s.pg.wait_for_timeout(300)
        undo(3)
        s.click_text("kanban:column-apply")
        s.pg.wait_for_timeout(2500)
        want = [was[0] + " one", *was[1:]]
        rec("column name: undo in the next column, saved", bool(s.wait_for(lambda: columns() == want, 10)), columns())

        # Renaming on the board itself, twice.
        for again in (False, True):
            s.double_click_text("kanban:card:0:0")
            s.need_text("kanban:inline-title")
            s.pg.wait_for_timeout(500)
            if again:
                undo(3)
                rec("rename on the board: undo the second time", kanban("renaming") == "Alpha title one", repr(kanban("renaming")))
            else:
                s.pg.keyboard.press("End")
                s.pg.wait_for_timeout(300)
                s.pg.keyboard.type(" one")
                s.pg.wait_for_timeout(STEP)
            s.pg.keyboard.press("Enter")
            s.pg.wait_for_timeout(3000)
        rec("rename on the board: and saved", *saved(fid, 0, "title", "Alpha title one"))
    return bad


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-undo-stays-in-card", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-briefs/s101k/shots")))
    failed = [f for b in ((args.browser,) if args.browser else ("chromium", "firefox")) for f in check(b, args.testn)]
    print("RESULT", "FAIL" if failed else "PASS", flush=True)
    sys.exit(bool(failed))
