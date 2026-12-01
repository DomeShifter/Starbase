#!/usr/bin/env python3
"""Card #112: two people saving the same Kanban board at once lose nothing.

The second person is a plain API writer (PUT with If-Match, what another browser tab sends).
While this tab holds the card panel open, the outside save lands; saving the card then hits a
409 and must merge instead of showing an error."""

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
        name = f"Merge {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
        api = f"{root}/{row['id']}"
        kb = lambda: s.snapshot("home.kanban") or {}

        def put(change):
            ver = next(r for r in s.pg.request.get(root).json()["files"] if r["id"] == row["id"])["version"]
            board = s.pg.request.get(api).json()
            change(board)
            r = s.pg.request.put(api, data=board, headers={"If-Match": str(ver)})
            assert r.ok, r.status

        def add_card(title):
            s.click_text("kanban:add:0")
            s.click_text("kanban:card-title")
            s.pg.keyboard.type(title)
            s.click_text("kanban:apply-card")
            assert s.wait_for(lambda: title in str(kb().get("columns")) and not kb().get("dirty")), title

        add_card("Shared")
        # A: different cards. Open a new card, the other person adds theirs, then save mine.
        s.click_text("kanban:add:0")
        s.click_text("kanban:card-title")
        s.pg.keyboard.type("Mine")
        put(lambda b: b["columns"][1]["cards"].append(
            {"title": "Theirs", "description": "", "label": "", "due": "", "checklist": []}))
        assert s.wait_for(lambda: kb().get("changedElsewhere"), secs=10)
        s.click_text("kanban:apply-card")
        ok = s.wait_for(lambda: all(t in str(kb().get("columns")) for t in ("Mine", "Theirs")) and not kb().get("dirty"), secs=15)
        assert ok, str(kb())[:600]
        saved = str(s.pg.request.get(api).json())
        assert "Mine" in saved and "Theirs" in saved, saved[:400]
        assert not kb().get("notice")

        # B: the same card. I open "Shared" and rename it; they rename it too.
        s.click_text("kanban:expand:0:0")
        s.click_text("kanban:card-title")
        s.pg.keyboard.press("End")
        s.pg.keyboard.type(" by me")
        put(lambda b: b["columns"][0]["cards"][0].update(title="Shared by them"))
        assert s.wait_for(lambda: kb().get("changedElsewhere"), secs=10)
        s.click_text("kanban:apply-card")
        ok = s.wait_for(lambda: kb().get("notice") and not kb().get("dirty"), secs=15)
        assert ok, str(kb())[:600]
        cols = str(kb().get("columns"))
        # Card 172: no "(your copy)" twin any more; mine is kept and theirs is in a [Clash] note.
        assert "Shared by me" in cols and "(your copy)" not in cols, cols
        saved = [c for c in s.pg.request.get(api).json()["columns"][0]["cards"] if c["title"].startswith("Shared")]
        assert len(saved) == 1 and "Shared by them" in saved[0]["description"], saved
        assert s.wait_text("kanban:merge-notice")
        s.shot(f"kanban-merge-{browser}")
        s.click_text("kanban:merge-notice-ok")
        assert s.wait_for(lambda: not kb().get("notice"))
        print(f"PASS {browser}: different-card merge, same-card clash kept as a note + notice", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-merge-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/kbm")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
