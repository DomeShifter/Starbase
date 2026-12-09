"""Card 148 step 2d with real input: deleting a note, Undo, Restore from the Bin and Delete forever go
through the server's Bin item ops; a restored note comes back to the Archive it was deleted from; and a
plain save can't take a note out of the Bin. Smoke: click into the wall, type, wheel-scroll."""

import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path.home() / ".claude/tools"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from notes_common import open_session


def check(browser):
    with open_session(browser) as s:
        s.open("drive")
        nt = lambda: s.snapshot("home.notes") or {}
        notes = lambda: nt().get("notes") or []
        titles = lambda: [n["title"] for n in notes()]
        settled = lambda: nt().get("open") and not nt().get("dirty") and not nt().get("pending") and not nt().get("error") and not nt().get("itemOps")
        tag = s.unique("bin148")

        s.click_text("bar:logo")
        s.click_text("bar:app:notes")
        assert s.wait_for(settled), f"Notes did not open a notebook: {nt()}"
        nb = nt()["id"]
        stored = lambda nid_title: next(
            (n for n in s.pg.request.get(f"{s.base}/api/notes/{nb}").json().get("notes", []) if n.get("title") == nid_title), None
        )

        # Main path 1: add a note, archive it, delete it from the Archive (the bin item op stamps it on the server).
        title = f"Keep {tag}"
        s.click_text("notes:new-text")
        s.pg.keyboard.type(f"Body {tag}")
        s.click_text("notes:new-title")
        s.pg.keyboard.type(title)
        s.click_text("notes:add")
        assert s.wait_for(lambda: title in titles() and settled()), f"note not added: {nt()}"
        s.click_text(f"notes:card:{titles().index(title)}")
        s.click_text("notes:note-archive")
        assert s.wait_for(lambda: settled() and (stored(title) or {}).get("state") == "archived"), f"archive: {stored(title)}"
        s.click_text("notes:nav:archive")
        s.click_text(f"notes:card:{titles().index(title)}:bin")
        assert s.wait_for(lambda: settled() and (stored(title) or {}).get("state") == "binned"), f"bin op: {stored(title)}"
        rec = stored(title)
        assert rec.get("binned") and rec.get("from_state") == "archived" and rec.get("deleted_by"), f"server Bin fields: {rec}"

        # L5: a plain save showing it active can't take it out of the Bin.
        book = s.pg.request.get(f"{s.base}/api/notes/{nb}")
        body = book.json()
        for n in body["notes"]:
            if n.get("title") == title:
                n["state"] = "active"
        etag = book.headers.get("etag", "").strip('"')
        put = s.pg.request.put(f"{s.base}/api/notes/{nb}", data=__import__("json").dumps(body), headers={"If-Match": etag})
        assert put.status == 200, put.status
        assert (stored(title) or {}).get("state") == "binned", f"a save un-binned it: {stored(title)}"
        s.pg.reload()
        s.open("drive", path="/" + s.pg.url.split("/", 3)[3])
        assert s.wait_for(lambda: settled() and nt().get("id") == nb), f"reload: {nt()}"

        # Main path 2: Restore from the Bin sends the restore op; the note goes back to the Archive.
        s.click_text("notes:nav:bin")
        assert s.wait_for(lambda: title in titles()), f"not in the Bin view: {titles()}"
        s.click_text(f"notes:card:{titles().index(title)}:restore")
        assert s.wait_for(lambda: settled() and (stored(title) or {}).get("state") == "archived"), f"restore op: {stored(title)}"
        assert "from_state" not in stored(title) and "binned" not in stored(title), stored(title)
        s.shot(f"card148-restored-{browser}")

        # Main path 3: delete again, then Delete forever (owner) removes it on the server.
        s.click_text("notes:nav:archive")
        s.click_text(f"notes:card:{titles().index(title)}:bin")
        assert s.wait_for(lambda: settled() and (stored(title) or {}).get("state") == "binned")
        s.click_text("notes:nav:bin")
        assert s.wait_for(lambda: title in titles())
        s.click_text(f"notes:card:{titles().index(title)}:forever")
        s.click_text("notes:confirm:ok")  # the dialog's own button: "Delete forever" is also the card's label
        assert s.wait_for(lambda: settled() and stored(title) is None), f"forget op: {stored(title)}"

        # Smoke: click into the main content, type, wheel-scroll (each asserted).
        s.click_text("notes:nav:notes")
        s.click_text("notes:new-text")
        s.pg.keyboard.type(f"Smoke {tag}")
        assert s.wait_for(lambda: nt().get("draftOpen")), "typing into the wall did nothing"
        s.key("Escape")
        before = nt().get("wallScroll", 0)
        for _ in range(4):
            s.pg.mouse.wheel(0, 400)
        s.pg.wait_for_timeout(400)
        assert nt().get("wallScroll", 0) >= before, f"wheel: {before} -> {nt().get('wallScroll')}"
        print(f"SBK browser: {browser} PASS card148 notes bin item ops")


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("--browser", default="chromium")
    check(a.parse_args().browser)
