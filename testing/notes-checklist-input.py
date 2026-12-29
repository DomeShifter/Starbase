#!/usr/bin/env python3
"""Starbase Notes checklists, pin and colour with real input (Chromium and Firefox): make a checklist in
the box at the top, tick rows on the card, add / drag / remove / tick rows in the note dialog, switch a
note between text and checklist, pin (hover button, right-click menu, dialog), every colour (right-click
menu) plus one in the dialog, and a reload keeps it all."""

import argparse
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from notes_common import open_session

COLOURS = ["blue", "teal", "sage", "amber", "red", "pink", "purple", "grey"]


def check(browser):
    with open_session(browser) as s:
        s.open("drive", path="/?test&app=notes")
        nt = lambda: s.snapshot("home.notes") or {}
        notes = lambda: nt().get("notes") or []
        saved = lambda: nt().get("open") and not nt().get("dirty") and not nt().get("pending") and not nt().get("error")
        tag = s.unique("n")
        shop, plain = f"Shop {tag}", f"Plain {tag}"
        at = lambda title: next(i for i, n in enumerate(notes()) if n["title"] == title)
        note = lambda title: notes()[at(title)]
        rows = lambda title: [[on, words] for on, words in note(title)["items"]]
        typed = lambda lines: [s.pg.keyboard.type(line) or (i < len(lines) - 1 and s.pg.keyboard.press("Enter")) for i, line in enumerate(lines)]

        # 0. A notebook of its own, so nothing left by other runs is counted.
        assert s.wait_for(lambda: "notes:new-notebook" in (s.snapshot("targets") or {}), 20), nt()
        s.click_text("notes:new-notebook")
        s.click_text("new:name")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type(f"Lists {tag}")
        s.click_text("new:create")
        assert s.wait_for(lambda: saved() and nt().get("name") == f"Lists {tag}"), f"new notebook: {nt()}"
        book = nt()["id"]
        assert notes() == []

        # 1. A text note first (it must stay untouched by everything done to the checklist).
        s.click_text("notes:new-text")
        typed(["a", "b"])
        s.click_text("notes:new-title")
        s.pg.keyboard.type(plain)
        s.click_text("notes:add")
        assert s.wait_for(lambda: len(notes()) == 1 and saved()), f"text note not added: {nt()}"
        assert note(plain)["text"] == "a\nb" and note(plain)["items"] == []

        # 2. A checklist from the box at the top: "Checklist", one row per line.
        s.click_text("notes:new-text")
        s.click_text("notes:new-list")
        assert s.wait_for(lambda: nt().get("draftList")), "the Checklist button did nothing"
        s.click_text("notes:new-text")
        typed(["milk", "eggs", "bread"])
        s.click_text("notes:new-title")
        s.pg.keyboard.type(shop)
        s.click_text("notes:add")
        assert s.wait_for(lambda: len(notes()) == 2 and saved()), f"checklist not added: {nt()}"
        assert rows(shop) == [[False, "milk"], [False, "eggs"], [False, "bread"]] and note(shop)["text"] == "", note(shop)
        assert not nt().get("draftList"), "the box should be back to a text note"
        plain_before = note(plain)

        # 3. Tick on the card. Ticked rows sink: "milk" is then the card's last row, where a click unticks it.
        s.click_text(f"notes:card:{at(shop)}:item:0")
        assert s.wait_for(lambda: rows(shop)[0] == [True, "milk"] and saved()), f"tick on the card: {rows(shop)}"
        assert not nt().get("noteDialog"), "a tick must not open the note"
        s.click_text(f"notes:card:{at(shop)}:item:0")
        assert s.wait_for(lambda: rows(shop)[1] == [True, "eggs"] and saved()), "the first row shown should now be eggs"
        s.click_text(f"notes:card:{at(shop)}:item:2")  # eggs, the last of the two done rows
        assert s.wait_for(lambda: rows(shop)[1] == [False, "eggs"] and saved()), f"untick eggs: {rows(shop)}"
        s.click_text(f"notes:card:{at(shop)}:item:2")  # milk, now the only done row
        assert s.wait_for(lambda: rows(shop) == [[False, "milk"], [False, "eggs"], [False, "bread"]] and saved()), f"untick: {rows(shop)}"

        # 4. The dialog: add rows (Enter, and words left in the field), drag, remove, tick.
        s.click_text(f"notes:card:{at(shop)}:title")
        assert s.wait_for(lambda: nt().get("noteDialog") and nt().get("noteList")), "the checklist did not open as a list"
        s.click_text("notes:item-new")
        s.pg.keyboard.type("tea")
        s.pg.keyboard.press("Enter")
        assert s.wait_for(lambda: [w for _, w in nt()["noteItems"]] == ["milk", "eggs", "bread", "tea"]), nt().get("noteItems")
        s.pg.keyboard.type("jam")  # the field keeps the focus after Enter; these words are kept by "Done"
        t = s.snapshot("targets")
        start, end = t["notes:item:0:grip"], t["notes:item:2:grip"]
        ox, oy = s.origin()
        xp = lambda p: [str(round(ox + p[0])), str(round(oy + p[1]))]
        mid = ((start[0] + end[0]) / 2, (start[1] + end[1]) / 2)
        subprocess.run(["xdotool", "mousemove", *xp(start), "mousedown", "1", "sleep", "0.1", "mousemove", *xp(mid),
                        "sleep", "0.1", "mousemove", *xp(end), "sleep", "0.15", "mouseup", "1"], check=True)
        assert s.wait_for(lambda: [w for _, w in nt()["noteItems"]] == ["eggs", "bread", "milk", "tea"]), f"drag: {nt().get('noteItems')}"
        s.click_text("notes:item:0:remove")
        assert s.wait_for(lambda: [w for _, w in nt()["noteItems"]] == ["bread", "milk", "tea"]), f"remove: {nt().get('noteItems')}"
        s.click_text("notes:item:0:tick")
        assert s.wait_for(lambda: nt()["noteItems"][0] == [True, "bread"]), f"tick in the dialog: {nt().get('noteItems')}"
        s.shot(f"notes-list-dialog-{browser}")
        s.click_text("notes:note-done")
        want = [[True, "bread"], [False, "milk"], [False, "tea"], [False, "jam"]]
        assert s.wait_for(lambda: not nt().get("noteDialog") and rows(shop) == want and saved()), f"dialog rows: {rows(shop)}"

        # 5. One or the other: a text note becomes a checklist (a row per line) and back again.
        s.click_text(f"notes:card:{at(plain)}:title")
        assert s.wait_for(lambda: nt().get("noteDialog") and nt().get("noteList") is False)
        s.click_text("notes:note-list")
        assert s.wait_for(lambda: nt().get("noteList") and nt()["noteItems"] == [[False, "a"], [False, "b"]]), nt().get("noteItems")
        s.click_text("notes:note-list")
        assert s.wait_for(lambda: nt().get("noteList") is False and nt()["noteItems"] == [])
        s.click_text("notes:note-done")
        assert s.wait_for(lambda: not nt().get("noteDialog") and saved())
        # An open note is saved while it is open (card 700), also between the two switches: only its date may move.
        moved = {k: (plain_before[k], v) for k, v in note(plain).items() if v != plain_before[k]}
        print(f"text -> checklist -> text changed: {moved}", flush=True)
        assert set(moved) <= {"modified"}, f"text -> checklist -> text must leave the note as it was: {moved}"

        # 6. Pin: the button on the card under the pointer, the right-click menu, the dialog.
        assert notes()[0]["title"] == shop and not note(shop)["pinned"]
        x, y = s._locate(f"notes:card:{at(plain)}:title")
        s._at(x, y)
        s.click_text(f"notes:card:{at(plain)}:pin")
        assert s.wait_for(lambda: note(plain)["pinned"] and notes()[0]["title"] == plain and saved()), "the card's Pin button"
        s.click_text(f"notes:card:{at(plain)}:title", button=3)
        s.click_text("Unpin")
        assert s.wait_for(lambda: not note(plain)["pinned"] and notes()[0]["title"] == shop and saved()), "right-click Unpin"
        s.click_text(f"notes:card:{at(plain)}:title", button=3)
        s.click_text("Pin to top")
        assert s.wait_for(lambda: note(plain)["pinned"] and notes()[0]["title"] == plain and saved()), "right-click Pin to top"
        s.click_text(f"notes:card:{at(shop)}:title")
        assert s.wait_for(lambda: nt().get("noteDialog"))
        s.click_text("notes:note-pin")
        s.click_text("notes:note-done")
        assert s.wait_for(lambda: note(shop)["pinned"] and saved()), "Pin in the dialog"
        assert [n["title"] for n in notes()] == [shop, plain], "both pinned: newest first"
        assert rows(shop) == want, "pinning must not touch the rows"

        # 7. Every colour from the right-click menu, then none; one more through the dialog.
        for name in COLOURS + ["none"]:
            s.click_text(f"notes:card:{at(plain)}:title", button=3)
            s.click_text(f"notes:colour:{name}")
            expect = None if name == "none" else name
            assert s.wait_for(lambda: note(plain)["colour"] == expect and saved()), f"colour {name}: {note(plain)}"
        assert note(shop)["colour"] is None, "another note's colour must not change"
        s.click_text(f"notes:card:{at(shop)}:title")
        assert s.wait_for(lambda: nt().get("noteDialog"))
        s.click_text("notes:colour:sage")
        s.click_text("notes:note-done")
        assert s.wait_for(lambda: note(shop)["colour"] == "sage" and saved()), "colour in the dialog"
        s.shot(f"notes-pinned-colour-{browser}")

        # 8. On disk and after a reload.
        on_disk = {n["title"]: n for n in s.pg.request.get(f"{s.base}/api/notes/{book}").json()["notes"]}
        assert on_disk[shop]["items"] == want and on_disk[shop]["pinned"] is True and on_disk[shop]["colour"] == "sage", on_disk[shop]
        assert on_disk[plain]["text"] == "a\nb" and "items" not in on_disk[plain] and "colour" not in on_disk[plain], on_disk[plain]
        s.pg.reload()
        s.open("drive", path="/" + s.pg.url.split("/", 3)[3])
        assert s.wait_for(lambda: saved() and nt().get("id") == book), "reload left the notebook"
        assert [n["title"] for n in notes()] == [shop, plain] and rows(shop) == want and note(shop)["colour"] == "sage"
        print(f"PASS {browser}: checklist from the box, tick on card, dialog add/drag/remove/tick, text<->list, pin x3, {len(COLOURS)} colours + none, reload", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    args = parser.parse_args()
    for browser in [args.browser] if args.browser else ["chromium", "firefox"]:
        check(browser)
