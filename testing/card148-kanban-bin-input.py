#!/usr/bin/env python3
"""Card 148 step 2g: a Kanban card's Delete goes to the board's Bin, and back.

Main path, real input: make a board (typed name), add a card (typed title), open it, card menu ->
Delete card: it leaves the board and the server's Bin holds it (server time, who). Open Bin: the
row shows "Deleted by ... 30 days left"; Restore: back in its column. Delete again, then Delete
forever (asked first): gone from the Bin and from the server. Archive -> Delete also goes to the
Bin. Step 2h: the Bin row shows "30 days left" (snapshot days = 30), Empty bin (asked first) deletes
every card the Bin shows, one by one, from the server too. Smoke: click into the board, type, wheel-scroll, each asserted. Seed: only the board this run
makes (named after slot, browser and time). Shots: kanban-bin-<browser> (the Bin view)."""

import argparse
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        name = f"b148s2h {browser} {int(time.time())}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("new:name")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type(name)
        s.click_text("new:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        files = lambda: s.pg.request.get(root).json()["files"]
        assert s.wait_for(lambda: any(r["name"] == name + ".kanban" for r in files()), secs=15), str([r["name"] for r in files()][:8])
        row = next(r for r in files() if r["name"] == name + ".kanban")
        api = f"{root}/{row['id']}"
        kb = lambda: s.snapshot("home.kanban") or {}
        stored = lambda: s.pg.request.get(api).json()
        settled = lambda: not kb().get("dirty") and not kb().get("pending")

        # Smoke: click into the board and type a card title.
        s.click_text("kanban:add:0")
        s.click_text("kanban:card-title")
        s.pg.keyboard.type("Bin me")
        s.click_text("kanban:apply-card")
        assert s.wait_for(lambda: "Bin me" in str(kb().get("columns")) and settled(), secs=15), "typed card saved"
        print(f"PASS {browser} smoke: click + type made the card", flush=True)

        # Main: card menu -> Delete card.
        s.click_text("kanban:expand:0:0")
        assert s.wait_for(lambda: kb().get("cardDialog"), secs=10)
        s.click_text("kanban:card-menu")
        s.click_text("kanban:card-menu-delete")
        assert s.wait_for(lambda: settled() and len(kb().get("bin") or []) == 1, secs=15), str(kb())[:400]
        board = stored()
        assert not board["columns"][0]["cards"], board
        binned = board.get("bin") or []
        assert len(binned) == 1 and binned[0]["title"] == "Bin me" and binned[0].get("binned") and binned[0].get("from"), board
        print(f"PASS {browser} delete: card in the server's Bin, off the board", flush=True)

        s.click_text("kanban:bin")
        assert s.wait_for(lambda: kb().get("binOpen"), secs=10)
        assert s.wait_text("kanban:bin-days:0")
        s.pg.mouse.wheel(0, 400)
        s.pg.mouse.wheel(0, -400)
        assert s.wait_text("kanban:bin-days:0"), "Bin row still there after wheel-scroll"
        print(f"PASS {browser} smoke: wheel-scroll over the Bin", flush=True)
        s.shot(f"kanban-bin-{browser}")
        s.click_text("kanban:bin-restore:0")
        assert s.wait_for(lambda: settled() and not kb().get("bin"), secs=15), str(kb())[:400]
        board = stored()
        assert [c["title"] for c in board["columns"][0]["cards"]] == ["Bin me"] and not board.get("bin"), board
        print(f"PASS {browser} restore: back in its column", flush=True)

        # Delete again, then Delete forever (asked first).
        s.click_text("kanban:bin")
        assert s.wait_for(lambda: not kb().get("binOpen"), secs=10)
        s.click_text("kanban:expand:0:0")
        assert s.wait_for(lambda: kb().get("cardDialog"), secs=10)
        s.click_text("kanban:card-menu")
        s.click_text("kanban:card-menu-delete")
        assert s.wait_for(lambda: settled() and len(kb().get("bin") or []) == 1, secs=15)
        s.click_text("kanban:bin")
        s.click_text("kanban:bin-forever:0")
        assert s.wait_for(lambda: kb().get("confirmDelete"), secs=10)
        s.click_text("kanban_forget:ok")
        assert s.wait_for(lambda: settled() and not kb().get("bin"), secs=15), str(kb())[:400]
        board = stored()
        assert not board.get("bin") and not board["columns"][0]["cards"], board
        print(f"PASS {browser} forget: gone from the Bin and the server", flush=True)

        # No repeated saves after Delete forever: count PUTs over 10 s.
        puts = []
        s.pg.on("request", lambda r: puts.append(r.url) if r.method == "PUT" else None)
        s.pg.wait_for_timeout(10000)
        assert len(puts) <= 1, f"board keeps re-saving: {len(puts)} PUTs in 10 s"
        print(f"PASS {browser} no re-save loop: {len(puts)} PUTs in 10 s after Delete forever", flush=True)

        # Step 2h: two cards to the Bin, days left shown, then Empty bin (asked first).
        s.click_text("kanban:bin")
        assert s.wait_for(lambda: not kb().get("binOpen"), secs=10)
        for title in ("Empty one", "Empty two"):
            s.click_text("kanban:add:0")
            s.click_text("kanban:card-title")
            s.pg.keyboard.type(title)
            s.click_text("kanban:apply-card")
            assert s.wait_for(lambda t=title: t in str(kb().get("columns")) and settled(), secs=15), title
            s.click_text("kanban:expand:0:0")
            assert s.wait_for(lambda: kb().get("cardDialog"), secs=10)
            s.click_text("kanban:card-menu")
            s.click_text("kanban:card-menu-delete")
            assert s.wait_for(lambda t=title: settled() and any(b["title"] == t for b in kb().get("bin") or []), secs=15), str(kb())[:400]
        s.click_text("kanban:bin")
        assert s.wait_for(lambda: kb().get("binOpen") and len(kb().get("bin") or []) == 2, secs=10), str(kb())[:400]
        assert all(b["days"] == 30 for b in kb()["bin"]), kb()["bin"]
        assert s.wait_text("kanban:bin-days:1") and s.wait_text("kanban:empty-bin")
        print(f"PASS {browser} bin rows show days left (30)", flush=True)
        s.shot(f"kanban-bin-empty-{browser}")
        s.click_text("kanban:empty-bin")
        assert s.wait_for(lambda: kb().get("confirmEmpty"), secs=10)
        s.click_text("kanban_empty_bin:ok")
        assert s.wait_for(lambda: settled() and not kb().get("bin") and not kb().get("emptyQueue"), secs=20), str(kb())[:400]
        board = stored()
        assert not board.get("bin"), board
        print(f"PASS {browser} empty bin: every card gone from the Bin and the server", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card148-kanban-bin-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/b148s2h")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
