#!/usr/bin/env python3
"""Card 172: two people editing the same Kanban card keep each other's changes.

The second person is a plain API writer (PUT with If-Match, what another browser tab sends).
A: the panel is open (no edits yet), they tick an item; I edit the title and Apply: both kept.
B: I edit description line 1, they edit line 3, I press Reload: both lines kept, no note.
C: we both edit line 1: one card, both texts inside a [Clash] note, notice shown.
D: they delete the card while I have it open: a clear "deleted" notice, my text kept."""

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
        name = f"Both {uuid4().hex[:6]}"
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
        edit = lambda: kb().get("cardEdit") or {}

        def put(change):
            ver = next(r for r in s.pg.request.get(root).json()["files"] if r["id"] == row["id"])["version"]
            board = s.pg.request.get(api).json()
            change(board)
            r = s.pg.request.put(api, data=board, headers={"If-Match": str(ver)})
            assert r.ok, r.status

        def card(b):
            return b["columns"][0]["cards"][0]

        def reset():
            put(lambda b: card(b).update(title="Shared", description="one\ntwo\nthree", checklist=[[False, "Invite"]]))
            assert s.wait_for(lambda: "Shared" in str(kb().get("columns")) and not kb().get("changedElsewhere"), secs=15)

        s.click_text("kanban:add:0")
        s.click_text("kanban:card-title")
        s.pg.keyboard.type("Shared")
        s.click_text("kanban:apply-card")
        assert s.wait_for(lambda: "Shared" in str(kb().get("columns")) and not kb().get("dirty")), "card added"

        # A: their tick lands while my panel is open and untouched; then I edit the title.
        reset()
        s.click_text("kanban:expand:0:0")
        assert s.wait_for(lambda: kb().get("cardDialog"))
        put(lambda b: card(b)["checklist"][0].__setitem__(0, True))
        assert s.wait_for(lambda: (edit().get("checklist") or [{}])[0].get("done"), secs=15), str(edit())
        s.click_text("kanban:card-title")
        s.pg.keyboard.press("End")
        s.pg.keyboard.type(" trip")
        s.click_text("kanban:apply-card")
        assert s.wait_for(lambda: not kb().get("dirty") and not kb().get("pending"), secs=15)
        saved = card(s.pg.request.get(api).json())
        assert saved["title"] == "Shared trip" and saved["checklist"][0][0] is True, saved
        print(f"PASS {browser} A: tick + title both kept", flush=True)

        # B: different description lines.
        reset()
        s.click_text("kanban:expand:0:0")
        assert s.wait_for(lambda: kb().get("cardDialog") and "kanban:card-description" in (s.snapshot().get("targets") or {}), secs=10), ("panel did not open", str(kb())[:300])
        s.click_text("kanban:card-description")
        s.pg.keyboard.press("Control+Home")
        s.pg.keyboard.type("my ")
        put(lambda b: card(b).update(description="one\ntwo\ntheir three"))
        assert s.wait_for(lambda: kb().get("changedElsewhere"), secs=15)
        s.click_text("kanban:reload-dialog")
        assert s.wait_for(lambda: edit().get("description") == "my one\ntwo\ntheir three", secs=10), str(edit())
        assert not kb().get("notice"), kb().get("notice")
        s.click_text("kanban:apply-card")
        assert s.wait_for(lambda: not kb().get("dirty") and not kb().get("pending"), secs=15)
        assert card(s.pg.request.get(api).json())["description"] == "my one\ntwo\ntheir three"
        print(f"PASS {browser} B: different lines both kept", flush=True)

        # C: the same line: one card, a [Clash] note holding both.
        reset()
        s.click_text("kanban:expand:0:0")
        assert s.wait_for(lambda: kb().get("cardDialog") and "kanban:card-description" in (s.snapshot().get("targets") or {}), secs=10), ("panel did not open", str(kb())[:300])
        s.click_text("kanban:card-description")
        s.pg.keyboard.press("Control+Home")
        s.pg.keyboard.type("my ")
        put(lambda b: card(b).update(description="their one\ntwo\nthree"))
        assert s.wait_for(lambda: kb().get("changedElsewhere"), secs=15)
        s.click_text("kanban:reload-dialog")
        assert s.wait_for(lambda: "[Clash]" in (edit().get("description") or ""), secs=10), str(edit())
        assert kb().get("notice") and s.wait_text("kanban:merge-notice")
        s.click_text("kanban:apply-card")
        assert s.wait_for(lambda: not kb().get("dirty") and not kb().get("pending"), secs=15)
        board = s.pg.request.get(api).json()
        assert len(board["columns"][0]["cards"]) == 1, "no twin card"
        text = card(board)["description"]
        assert "my one" in text and "their one" in text and "(your copy)" not in str(board), text
        s.shot(f"kanban-keep-both-{browser}")
        s.click_text("kanban:merge-notice-ok")
        print(f"PASS {browser} C: same line kept as a clash note, no twin", flush=True)

        # D: they delete the card while I have it open.
        s.click_text("kanban:expand:0:0")
        assert s.wait_for(lambda: kb().get("cardDialog"))
        put(lambda b: b["columns"][0]["cards"].clear())
        assert s.wait_for(lambda: "deleted the card" in (kb().get("notice") or ""), secs=15), str(kb())[:600]
        assert edit().get("new") is True and edit().get("title") == "Shared"
        print(f"PASS {browser} D: deleted-elsewhere notice", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-keep-both-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k172")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
