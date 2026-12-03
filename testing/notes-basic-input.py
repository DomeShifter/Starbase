#!/usr/bin/env python3
"""Starbase Notes basics with real input: open Notes from the app switcher and from Drive, add / edit /
delete a text note, reload stays in the notebook, Back returns to Drive (Chromium and Firefox)."""

import argparse
from pathlib import Path
import sys
import time
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        nt = lambda: s.snapshot("home.notes") or {}
        titles = lambda: [n["title"] for n in nt().get("notes") or []]
        saved = lambda: nt().get("open") and not nt().get("dirty") and not nt().get("pending") and not nt().get("error")
        files = lambda: s.pg.request.get(s.base + "/api/files").json()["files"]
        tag = uuid4().hex[:6]

        # 1. App switcher -> Notes: straight into a notebook (made as "Notes" the first time), address ?notes=<id>.
        s.click_text("bar:logo")
        s.click_text("bar:app:notes")
        assert s.wait_for(saved), f"Notes did not open a notebook: {nt()}"
        first = nt()["id"]
        assert first and nt().get("urlNotes") == first, nt()
        assert s.wait_text("notes:search") and s.wait_for(lambda: nt().get("notebooks")), "shared top bar + side menu notebooks"
        assert s.pg.title() == "Starbase Notes", s.pg.title()
        before = len(titles())

        # 2. Add a note: click the box, type, click "Add note".
        s.click_text("notes:new-text")
        assert s.wait_text("notes:new-title"), "the box did not open"
        s.pg.keyboard.type(f"Body {tag}")
        s.click_text("notes:new-title")
        s.pg.keyboard.type(f"Milk {tag}")
        s.click_text("notes:add")
        assert s.wait_for(lambda: f"Milk {tag}" in titles() and saved()), f"note not added: {nt()}"
        assert len(titles()) == before + 1 and titles()[0] == f"Milk {tag}", "a new note goes first"
        # ... and by clicking away from the box.
        s.click_text("notes:new-text")
        s.pg.keyboard.type(f"Away {tag}")
        s.click_text("bar:logo")
        assert s.wait_for(lambda: any(n["text"] == f"Away {tag}" for n in nt().get("notes") or []) and saved()), "click-away did not keep the note"
        s.key("Escape")  # the logo click may have opened the app switcher
        s.shot(f"notes-wall-{browser}")

        # 3. Edit: click the card (the Milk note is second now), change the title, Done.
        s.click_text("notes:card:1")
        assert s.wait_for(lambda: nt().get("noteDialog")), "the note dialog did not open"
        s.click_text("notes:note-title")
        s.pg.keyboard.press("End")
        s.pg.keyboard.type(" and eggs")
        s.click_text("notes:note-done")
        assert s.wait_for(lambda: f"Milk {tag} and eggs" in titles() and saved()), f"edit lost: {titles()}"

        # 4. Reload stays in the notebook, with the notes that were saved.
        s.pg.reload()
        s.open("drive", path="/" + s.pg.url.split("/", 3)[3])
        assert s.wait_for(lambda: saved() and nt().get("id") == first), "reload left the notebook"
        assert f"Milk {tag} and eggs" in titles(), "the saved note is gone after reload"

        # 5. Delete: to the notebook's bin, Undo brings it back, delete again.
        count, binned = len(titles()), nt().get("binned") or 0
        at = titles().index(f"Milk {tag} and eggs")
        s.click_text(f"notes:card:{at}")
        s.click_text("notes:note-delete")
        assert s.wait_for(lambda: len(titles()) == count - 1 and saved()), "delete did nothing"
        assert nt().get("binned") == binned + 1, "a deleted note is kept in the bin"
        s.click_text("message:undo")  # the shared message bar names its Undo button (card 181)
        assert s.wait_for(lambda: len(titles()) == count and saved()), "Undo did not restore the note"
        s.click_text(f"notes:card:{at}")
        s.click_text("notes:note-delete")
        assert s.wait_for(lambda: len(titles()) == count - 1 and saved())
        on_disk = s.pg.request.get(f"{s.base}/api/files/{first}").json()
        assert on_disk["format"] == 1 and any(n["state"] == "binned" and n["title"].startswith(f"Milk {tag}") for n in on_disk["notes"])

        # 6. Back returns to Drive (the page the notebook was opened from); Forward reopens it.
        s.pg.go_back()
        assert s.wait_for(lambda: s.pg.title() == "Starbase Drive"), s.pg.title()
        assert s.pg.title() == "Starbase Drive", s.pg.title()
        s.pg.go_forward()
        assert s.wait_for(lambda: saved() and nt().get("id") == first), "Forward lost the notebook"
        s.pg.go_back()
        assert s.wait_for(lambda: not s.snapshot("home.notes"))

        # 7. Drive: New -> New notebook makes a .notes file; opening it from the file list sets the address,
        #    reload stays, Back = Drive.
        name = f"Shop {tag}"
        s.click_text("New")
        s.click_text("New notebook")
        s.click_text("notes:notebook-name")
        s.pg.keyboard.type(name)
        s.click_text("notes:create")
        assert s.wait_for(lambda: saved() and nt().get("name") == name + ".notes"), f"new notebook: {nt()}"
        second = nt()["id"]
        assert second != first and nt().get("urlNotes") == second and titles() == []
        assert any(r["name"] == name + ".notes" for r in files()), "the notebook is not a Drive file"
        s.pg.go_back()
        assert s.wait_for(lambda: not s.snapshot("home.notes")), "Back after New notebook should show Drive"
        assert s.wait_text(f"item:{name}.notes"), "the notebook is not in Drive's list"
        # Files open in a new tab, as in Google Drive (8e5e18a3, testing/new-tab-input.py); the Drive tab stays.
        def open_from_drive():
            drive = s.pg; before = len(drive.context.pages)
            s.double_click_text(f"item:{name}.notes")
            for _ in range(100):  # pump Playwright's loop: the new page is listed once it has processed events
                if len(drive.context.pages) == before + 1: break
                drive.wait_for_timeout(100)
            assert len(drive.context.pages) == before + 1, f"opening from Drive opened no new tab: {[p.url[-40:] for p in drive.context.pages]}"
            assert "notes=" not in drive.url, f"the Drive tab must stay on Drive: {drive.url}"
            s.pg = drive.context.pages[-1]
            assert "notes=" + second in s.pg.url, f"new tab address: {s.pg.url}"
            s.open("drive", path="/" + s.pg.url.split("/", 3)[3])
            assert s.wait_for(lambda: saved() and nt().get("id") == second), f"opening from Drive failed: url={s.pg.url} notes={nt()}"
            return drive
        drive = open_from_drive()
        assert nt().get("urlNotes") == second, "opening from Drive must set the address (card 57's bug in Kanban)"
        s.pg.reload()
        s.open("drive", path="/" + s.pg.url.split("/", 3)[3])
        assert s.wait_for(lambda: saved() and nt().get("id") == second), "reload after opening from Drive left the notebook"
        s.pg.close(); s.pg = drive; drive.bring_to_front(); time.sleep(1)
        assert not s.snapshot("home.notes"), "the Drive tab opened the notebook itself"
        drive = open_from_drive()
        s.pg.close(); s.pg = drive; drive.bring_to_front(); time.sleep(1)

        # 8. The side menu's notebook rows switch notebooks; the app switcher then reopens the one used last.
        s.click_text("bar:logo")
        s.click_text("bar:app:notes")
        assert s.wait_for(lambda: saved() and nt().get("id") == second), "Notes should open the notebook used last"
        # Notebooks are rows in the side menu (card 125); their order comes from the test hook.
        assert s.wait_for(lambda: any(b["id"] == first for b in nt().get("notebooks") or [])), nt().get("notebooks")
        index = [b["id"] for b in nt()["notebooks"]].index(first)
        s.click_text(f"notes:notebook:{index}")
        assert s.wait_for(lambda: saved() and nt().get("id") == first and nt().get("urlNotes") == first), "chooser did not switch"
        s.click_text("bar:logo"); s.pg.wait_for_timeout(1000); s.click_text("bar:app:drive")
        assert s.wait_for(lambda: not s.snapshot("home.notes") and "notes=" not in s.pg.url), "app switcher did not return to Drive"
        print(f"PASS {browser}: switcher, add (button + click-away), edit, reload, delete + undo, Back/Forward, Drive open, chooser", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/notes-basic-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/nts")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
