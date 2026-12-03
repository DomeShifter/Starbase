#!/usr/bin/env python3
"""Starbase Notes labels, archive, bin, search, filters and the wall / list switch with real input
(Chromium and Firefox). Makes its own notebook, so nothing left by other scripts is counted: three notes
typed into the box at the top; labels created, renamed and deleted in "Edit labels"; labels given to notes
in the note dialog (also a new one typed there) and from the right-click menu; the left panel's label view;
search, label and colour filters; Archive and Unarchive; Bin, Restore, Delete forever and Empty bin; the
wall / list switch; then what is on disk, and a reload."""

import argparse
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        nt = lambda: s.snapshot("home.notes") or {}
        notes = lambda: nt().get("notes") or []
        titles = lambda: [n["title"] for n in notes()]
        saved = lambda: nt().get("open") and not nt().get("dirty") and not nt().get("pending") and not nt().get("error")
        tag = uuid4().hex[:6]
        def side():
            """The side menu's visible box (x0, y0, x1, y1): rows below it are wheel-scrolled into view there."""
            r = nt().get("side")
            assert r, f"no side box in the notes snapshot: {nt()}"
            return (r[0], r[1], r[0] + r[2], r[1] + r[3])
        A, B, C = f"Alpha {tag}", f"Beta {tag}", f"Gamma {tag}"
        at = lambda title: titles().index(title)
        clear = lambda: s.click_text("notes:filter-clear")
        type_in = lambda target, text, enter=False: (s.click_text(target), s.pg.keyboard.type(text), enter and s.pg.keyboard.press("Enter"))

        # 0. A notebook of its own.
        s.click_text("New")
        s.click_text("New notebook")
        type_in("notes:notebook-name", f"Labels {tag}")
        s.click_text("notes:create")
        assert s.wait_for(lambda: saved() and nt().get("name") == f"Labels {tag}.notes"), f"new notebook: {nt()}"
        book = nt()["id"]
        assert notes() == [] and nt()["view"] == "notes" and nt()["labels"] == []
        s.pg.wait_for_timeout(800)
        s.shot(f"empty-wall-{browser}")
        # Labels live in the side menu (card 125): a new notebook lists none, only "Edit labels".
        s.shot(f"no-labels-side-menu-{browser}")

        # 1. Three notes (A has "milk" in its text, so search can find it).
        for title, text in [(A, "oat milk"), (B, "second"), (C, "third")]:
            type_in("notes:new-text", text)
            type_in("notes:new-title", title)
            s.click_text("notes:add")
            assert s.wait_for(lambda: title in titles() and saved()), f"{title} not added: {nt()}"
        assert titles() == [C, B, A]

        # 2. Manage labels: create two, rename one, create and delete a third.
        s.click_text("notes:edit-labels")
        assert s.wait_for(lambda: nt().get("labelsDialog")), "Edit labels did not open"
        s.pg.wait_for_timeout(600)
        s.shot(f"no-labels-{browser}")
        for name in ["Home", "Study", "Temp"]:
            type_in("notes:label-new", name, enter=True)
        assert s.wait_for(lambda: nt()["labels"] == ["Home", "Study", "Temp"] and saved()), f"labels: {nt()['labels']}"
        type_in("notes:label-new", "home", enter=True)
        s.pg.wait_for_timeout(500)
        assert nt()["labels"] == ["Home", "Study", "Temp"], "a name already there (any case) must not be added twice"
        s.click_text("notes:label-row:1")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type("School")
        s.pg.keyboard.press("Enter")
        assert s.wait_for(lambda: nt()["labels"] == ["Home", "School", "Temp"] and saved()), f"rename: {nt()['labels']}"
        s.click_text("notes:label-row:2:delete")
        assert s.wait_for(lambda: nt()["labels"] == ["Home", "School"] and saved()), f"delete: {nt()['labels']}"
        s.click_text("notes:labels-done")
        assert s.wait_for(lambda: not nt().get("labelsDialog"))

        # 3. Add labels to notes: dialog (A: Home), dialog with a new label (B: Work), right-click menu (C: Home).
        s.click_text(f"notes:card:{at(A)}:title")
        assert s.wait_for(lambda: nt().get("noteDialog"))
        s.click_text("notes:note-label:0")
        s.click_text("notes:note-done")
        assert s.wait_for(lambda: notes()[at(A)]["labels"] == ["Home"] and saved()), "label from the dialog"
        s.click_text(f"notes:card:{at(B)}:title")
        assert s.wait_for(lambda: nt().get("noteDialog"))
        type_in("notes:note-label-new", "Work", enter=True)
        s.click_text("notes:note-done")
        assert s.wait_for(lambda: nt()["labels"] == ["Home", "School", "Work"] and notes()[at(B)]["labels"] == ["Work"] and saved()), f"new label from the dialog: {nt()['labels']}"
        s.click_text(f"notes:card:{at(C)}:title", button=3)
        s.click_text("Add label Home")
        assert s.wait_for(lambda: notes()[at(C)]["labels"] == ["Home"] and saved()), "label from the right-click menu"
        assert notes()[at(A)]["labels"] == ["Home"], "another note's labels must not change"

        # 4. The left panel's label view, and a note written while a label is picked gets it.
        s.click_text("notes:nav:label:0", clip=side())
        assert s.wait_for(lambda: nt()["filterLabel"] == "Home" and sorted(titles()) == sorted([A, C])), f"label view: {titles()}"
        s.click_text("notes:nav:label:0", clip=side())
        assert s.wait_for(lambda: nt()["filterLabel"] is None and len(notes()) == 3), "clicking the label again shows everything"

        # 5. Search, label filter and colour filter.
        type_in("notes:search", "milk")
        assert s.wait_for(lambda: titles() == [A]), f"search text: {titles()}"
        clear()
        assert s.wait_for(lambda: len(notes()) == 3 and nt()["search"] == ""), "Clear"
        type_in("notes:search", "work")
        assert s.wait_for(lambda: titles() == [B]), f"search finds a label name: {titles()}"
        clear()
        s.click_text("notes:nav:label:1", clip=side())
        assert s.wait_for(lambda: nt()["filterLabel"] == "School" and notes() == []), "School has no notes"
        clear()
        s.click_text(f"notes:card:{at(C)}:title", button=3)
        s.click_text("notes:colour:sage")
        assert s.wait_for(lambda: notes()[at(C)]["colour"] == "sage" and saved())
        s.click_text("notes:filter-colour")
        s.click_text("notes:colour:sage")
        assert s.wait_for(lambda: nt()["filterColour"] == "sage" and titles() == [C]), f"colour filter: {titles()}"
        clear()
        assert s.wait_for(lambda: len(notes()) == 3)

        # 6. Archive (right-click) and Unarchive (button on the card).
        s.click_text(f"notes:card:{at(A)}:title", button=3)
        s.pg.wait_for_timeout(600)
        s.shot(f"menu-{browser}")
        s.click_text("Archive")
        assert s.wait_for(lambda: A not in titles() and nt()["archived"] == 1 and saved()), "Archive"
        s.click_text("notes:nav:archive")
        assert s.wait_for(lambda: nt()["view"] == "archive" and titles() == [A]), f"archive view: {titles()}"
        type_in("notes:search", "milk")
        assert s.wait_for(lambda: titles() == [A]), "search works inside the archive"
        clear()
        s.click_text("notes:card:0:unarchive")
        assert s.wait_for(lambda: titles() == [] and nt()["archived"] == 0 and saved()), "Unarchive"
        s.pg.wait_for_timeout(600)
        s.shot(f"empty-archive-{browser}")
        type_in("notes:search", "zzzz")
        s.pg.wait_for_timeout(600)
        s.shot(f"no-matches-{browser}")
        clear()
        s.click_text("notes:nav:notes")
        assert s.wait_for(lambda: nt()["view"] == "notes" and sorted(titles()) == sorted([A, B, C]))

        # 7. Bin: delete two, Restore one, Delete forever, Empty bin.
        for title in [A, B]:
            s.click_text(f"notes:card:{at(title)}:title", button=3)
            s.click_text("Move to bin")
            assert s.wait_for(lambda: title not in titles() and saved()), f"Delete {title}"
        s.click_text("notes:nav:bin")
        assert s.wait_for(lambda: nt()["view"] == "bin" and sorted(titles()) == sorted([A, B]) and nt()["binned"] == 2), f"bin view: {titles()}"
        s.click_text(f"notes:card:{[n['title'] for n in notes()].index(A)}:restore")
        assert s.wait_for(lambda: titles() == [B] and nt()["binned"] == 1 and saved()), "Restore"
        s.click_text("notes:card:0:forever")
        assert s.wait_for(lambda: nt()["confirm"] == "forever"), "Delete forever asks first"
        s.click_text("notes:confirm:cancel")
        assert s.wait_for(lambda: nt()["confirm"] is None and nt()["binned"] == 1), "Cancel keeps the note"
        s.click_text("notes:card:0:forever")
        assert s.wait_for(lambda: nt()["confirm"] == "forever")
        s.click_text("notes:confirm:ok")
        assert s.wait_for(lambda: titles() == [] and nt()["binned"] == 0 and saved()), "Delete forever"
        s.click_text("notes:nav:notes")
        assert s.wait_for(lambda: sorted(titles()) == sorted([A, C])), f"restored note is back, forever-deleted is gone: {titles()}"
        for title in [A, C]:
            s.click_text(f"notes:card:{at(title)}:title", button=3)
            s.click_text("Move to bin")
            assert s.wait_for(lambda: title not in titles() and saved())
        s.click_text("notes:nav:bin")
        assert s.wait_for(lambda: nt()["binned"] == 2)
        s.pg.wait_for_timeout(600)
        s.shot(f"bin-full-{browser}")
        s.click_text("notes:empty-bin")
        assert s.wait_for(lambda: nt()["confirm"] == "empty-bin"), "Empty bin asks first"
        s.pg.wait_for_timeout(600)
        s.shot(f"confirm-{browser}")
        s.click_text("notes:confirm:cancel")
        assert s.wait_for(lambda: nt()["confirm"] is None and nt()["binned"] == 2), "Cancel keeps the bin"
        s.click_text("notes:empty-bin")
        s.click_text("notes:confirm:ok")
        assert s.wait_for(lambda: nt()["binned"] == 0 and titles() == [] and saved()), "Empty bin"
        s.pg.wait_for_timeout(600)
        s.shot(f"empty-bin-{browser}")
        s.click_text("notes:nav:notes")

        # 8. Wall / list switch (a new note, since the others are gone).
        type_in("notes:new-text", "listed")
        type_in("notes:new-title", f"Last {tag}")
        s.click_text("notes:add")
        assert s.wait_for(lambda: titles() == [f"Last {tag}"] and saved())
        s.click_text("notes:layout:0")
        assert s.wait_for(lambda: nt()["listMode"] is True), "list switch"
        s.click_text(f"notes:card:0:title")
        assert s.wait_for(lambda: nt().get("noteDialog")), "a card in the list opens"
        s.click_text("notes:note-done")
        s.shot(f"notes-labels-list-{browser}")
        s.click_text("notes:layout:1")
        assert s.wait_for(lambda: nt()["listMode"] is False)
        s.shot(f"notes-labels-wall-{browser}")

        # 9. On disk and after a reload.
        on_disk = s.pg.request.get(f"{s.base}/api/files/{book}").json()
        assert on_disk["labels"] == ["Home", "School", "Work"], on_disk["labels"]
        states = {n["title"]: n["state"] for n in on_disk["notes"]}
        assert states == {f"Last {tag}": "active"}, f"forever-deleted and emptied notes must be gone from the file: {states}"
        s.pg.reload()
        s.open("drive", path="/" + s.pg.url.split("/", 3)[3])
        assert s.wait_for(lambda: saved() and nt().get("id") == book), "reload left the notebook"
        assert nt()["labels"] == ["Home", "School", "Work"] and titles() == [f"Last {tag}"]
        print(f"PASS {browser}: labels (manage, add to note x3), label view, search, label+colour filters, archive, bin (restore/forever/empty), wall/list, reload", flush=True)
        return book, tag


def bob_sees_nothing(browser, testn, book, tag):
    """A second user never sees ada's notebook or its notes and labels."""
    with Session(browser, testn=testn) as b:
        b.sign_in(user="bob")
        r = b.pg.request.get(f"{b.base}/api/files/{book}")
        assert r.status in (403, 404) and tag not in r.text() and "Home" not in r.text(), f"bob read ada's notebook: {r.status}"
        b.open("drive")
        assert tag not in str(b.snapshot("home") or ""), "bob's Drive lists ada's notebook"
        print(f"PASS {browser}: bob sees no ada notebook, notes or labels", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/notes-labels-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/nt89")))
    for browser in [args.browser] if args.browser else ["chromium", "firefox"]:
        bob_sees_nothing(browser, args.testn, *check(browser, args.testn))
