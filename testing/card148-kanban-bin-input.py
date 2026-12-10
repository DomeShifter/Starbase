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


def card(uid, title):
    return {"uid": uid, "title": title, "description": "", "label": "", "due": "", "checklist": []}


def check_review(browser, testn):
    """Review 2h on real input, two users: H1 sequence, Empty bin (card binned after the dialog opened is kept), partial 409
    note, then the Notes Bin (30-day text, days left, 640 px header) and Kanban Bin shots at 1280 and 640."""
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        name = f"b148s2h rev {browser} {int(time.time())}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("new:name")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type(name)
        s.click_text("new:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        files = lambda: s.pg.request.get(root).json()["files"]
        assert s.wait_for(lambda: any(r["name"] == name + ".kanban" for r in files()), secs=15)
        fid = next(r for r in files() if r["name"] == name + ".kanban")["id"]
        api = f"{root}/{fid}"
        assert s.pg.request.post(f"{api}/sharing", data={"people": {"bob": "edit"}}).ok
        ctxb = s.b.new_context(viewport={"width": 1280, "height": 800})
        assert ctxb.request.post(s.base + "/api/login", data={"username": "bob", "password": "bobspassword"}).ok
        kb = lambda: s.snapshot("home.kanban") or {}
        stored = lambda: s.pg.request.get(api).json()
        bin_titles = lambda: [c["title"] for c in stored().get("bin") or []]
        snap_titles = lambda: [c["title"] for c in kb().get("bin") or []]
        ver = next(r for r in files() if r["id"] == fid)["version"]
        board = stored()
        board["columns"][0]["cards"] = [card(11, "A"), card(12, "B"), card(13, "C"), card(14, "X"), card(15, "P"), card(16, "Q"), card(17, "R")]
        assert s.pg.request.put(api, data=board, headers={"If-Match": str(ver)}).ok
        for uid in (11, 12, 13):
            r = s.pg.request.post(f"{api}/kanban/{uid}/bin", data={})
            assert r.ok, (uid, r.status, r.text()[:200])
        assert bin_titles() == ["A", "B", "C"], bin_titles()
        stamp = lambda title: next(c["binned"] for c in stored()["bin"] if c["title"] == title)
        bob_post = lambda title_uid, op, title=None: ctxb.request.post(
            f"{api}/kanban/{title_uid}/{op}" + (f"?binned={stamp(title)}" if title else ""), data={})

        def open_bin():
            s.open(path=f"/?test&board={fid}")
            assert s.wait_for(lambda: kb().get("open"), secs=30), "board did not open"
            s.click_text("kanban:bin")
            assert s.wait_for(lambda: kb().get("binOpen"), secs=10)

        # 1) H1: Ada clicks Delete forever on B; Bob restores A; Ada polls; Ada clicks Yes.
        open_bin()
        assert s.wait_for(lambda: sorted(snap_titles()) == ["A", "B", "C"], secs=15), kb().get("bin")
        s.click_text(f"kanban:bin-forever:{snap_titles().index('B')}")
        assert s.wait_for(lambda: kb().get("confirmDelete"), secs=10), "Delete forever did not ask"
        polls = kb().get("polls") or 0
        r = bob_post(11, "restore", "A")
        assert r.ok, (r.status, r.text()[:200])
        assert s.wait_for(lambda: (kb().get("polls") or 0) > polls and sorted(snap_titles()) == ["B", "C"], secs=30), (kb().get("polls"), kb().get("bin"))
        assert kb().get("confirmDelete"), "the dialog closed on the poll"
        s.shot(f"kanban-h1-dialog-{browser}")
        s.click_text("kanban_forget:ok")
        assert s.wait_for(lambda: bin_titles() == ["C"], secs=20), f"H1 FAIL bin={bin_titles()}"
        now = stored()
        live = [c["title"] for c in now["columns"][0]["cards"]]
        assert "A" in live and "B" not in live and "B" not in str(now.get("bin")), now
        print(f"PASS {browser} H1: B gone for good, C still in the Bin, A on the board", flush=True)

        # 2) Empty bin: asks first; X binned by Bob after the dialog opened is NOT deleted.
        assert s.wait_for(lambda: snap_titles() == ["C"], secs=15), kb().get("bin")
        s.click_text("kanban:empty-bin")
        assert s.wait_for(lambda: kb().get("confirmEmpty"), secs=10), "Empty bin did not ask"
        s.shot(f"kanban-empty-dialog-{browser}")
        assert bob_post(14, "bin").ok
        s.click_text("kanban_empty_bin:ok")
        assert s.wait_for(lambda: bin_titles() == ["X"], secs=20), f"Empty bin FAIL bin={bin_titles()}"
        print(f"PASS {browser} Empty bin: C deleted, X (binned after the dialog opened) kept", flush=True)

        # 3) Partial 409: P, Q, R binned; the dialog opens for [X, P, Q, R]; Bob restores the last row before Yes.
        for uid in (15, 16, 17):
            assert s.pg.request.post(f"{api}/kanban/{uid}/bin", data={}).ok
        assert s.wait_for(lambda: len(snap_titles()) == 4, secs=30), kb().get("bin")
        s.click_text("kanban:empty-bin")
        assert s.wait_for(lambda: kb().get("confirmEmpty"), secs=10)
        last = snap_titles()[-1]
        uid_last, stamp_last = {"X": 14, "P": 15, "Q": 16, "R": 17}[last], stamp(last)
        # The tab's poll (every 5 s) would drop the restored card from the plan, so Bob acts right after a poll.
        polls = kb().get("polls") or 0
        assert s.wait_for(lambda: (kb().get("polls") or 0) > polls, secs=15), "no poll"
        assert ctxb.request.post(f"{api}/kanban/{uid_last}/restore?binned={stamp_last}", data={}).ok
        s.click_text("kanban_empty_bin:ok")
        import re
        assert s.wait_for(lambda: re.search(r"Deleted \d+ of 4", str(kb().get("binNote"))), secs=20), f"409 note missing: {kb().get('binNote')} bin={bin_titles()} snap={snap_titles()} polls={kb().get('polls')}"
        note = kb()["binNote"]
        assert "bin changed" in note, note
        assert last in [c["title"] for c in stored()["columns"][0]["cards"]], stored()
        s.shot(f"kanban-409-{browser}")
        print(f"PASS {browser} partial 409: note {note!r}; {last} restored by Bob stays on the board", flush=True)

        # 4) Kanban Bin days left (bin has cards after the 409): shots at 1280 and 640.
        assert s.pg.request.post(f"{api}/kanban/{uid_last}/bin", data={}).ok
        assert s.wait_for(lambda: snap_titles() == [last], secs=30), kb().get("bin")
        if not kb().get("binOpen"):
            s.click_text("kanban:bin")
        assert s.wait_text("kanban:bin-days:0")
        for w in (1280, 640):
            s.pg.set_viewport_size({"width": w, "height": 800})
            s.pg.wait_for_timeout(800)
            s.shot(f"kanban-bin-{w}-{browser}")

        # 4/5) Notes Bin: 30-day text, days left per note, header at 640 px.
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.open("drive")
        s.click_text("bar:logo")
        s.click_text("bar:app:notes")
        nt = lambda: s.snapshot("home.notes") or {}
        assert s.wait_for(lambda: nt().get("open") and not nt().get("dirty") and not nt().get("pending"), secs=30), nt()
        tag = f"nb{int(time.time())}"
        for k in range(2):
            s.click_text("notes:new-text")
            s.pg.keyboard.type(f"Body {tag}{k}")
            s.click_text("notes:new-title")
            s.pg.keyboard.type(f"Note {tag}{k}")
            s.click_text("notes:add")
            assert s.wait_for(lambda k=k: any(n["title"] == f"Note {tag}{k}" for n in nt().get("notes") or []) and not nt().get("pending"), secs=20)
            titles = [n["title"] for n in nt()["notes"]]
            s.click_text(f"notes:card:{titles.index(f'Note {tag}{k}')}")
            s.click_text("notes:note-archive")
            assert s.wait_for(lambda k=k: not any(n["title"] == f"Note {tag}{k}" for n in nt().get("notes") or []), secs=20)
            s.click_text("notes:nav:archive")
            titles = [n["title"] for n in nt()["notes"]]
            s.click_text(f"notes:card:{titles.index(f'Note {tag}{k}')}:bin")
            assert s.wait_for(lambda k=k: not any(n["title"] == f"Note {tag}{k}" for n in nt().get("notes") or []) and not nt().get("pending"), secs=20), nt()
            nb = nt()["id"]
            assert s.wait_for(lambda k=k: any(n.get("title") == f"Note {tag}{k}" and n.get("state") == "binned" for n in s.pg.request.get(f"{s.base}/api/notes/{nb}").json().get("notes", [])), secs=20), "note not binned on the server"
            s.click_text("notes:nav:notes")
        s.click_text("notes:nav:bin")
        assert s.wait_for(lambda: sum(tag in n["title"] for n in nt().get("notes") or []) == 2, secs=20), nt().get("notes")
        assert s.wait_text("notes:empty-bin"), "Empty bin button (the 30-day text row) missing"
        for w in (1280, 640):
            s.pg.set_viewport_size({"width": w, "height": 800})
            s.pg.wait_for_timeout(800)
            s.shot(f"notes-bin-{w}-{browser}")
        print(f"PASS {browser} Notes Bin reached with 2 binned notes; shots notes-bin-1280/640 to read the text", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card148-kanban-bin-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/b148s2h")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check_review(browser, args.testn)
        check(browser, args.testn)
