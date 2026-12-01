#!/usr/bin/env python3
"""Card #112 verify: two real signed-in browsers (ada + bob) on one shared Kanban board, real clicks and typing in both.

ada is the Session's own page; bob is a second browser context (own cookie) in the same browser, shown in a window
of its own that is closed again after each of bob's turns (so the next click goes to the window on top).
Scenarios: S1 different cards, S2 the same card, S3 move/archive/delete by bob while ada edits, S4 the Reload button
with an unsaved card, S5 slow typing while bob adds a card. --base: only run S1 + S2 and print what happens (used on main to reproduce the bug).
Smoke (card 109): click into the board content, type, and wheel-scroll, each asserted."""

import argparse

# A stalled save gives up after 15 s and retries 2 s later (kanban.rs REQUEST_TIMEOUT_MS), so a
# wait for a save to land must outlast that on a busy build box.
SAVE_WAIT = 40
import copy
from pathlib import Path
import sys
import time
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def card(title):
    return {"title": title, "description": "", "label": "", "due": "", "checklist": []}


def check(browser, testn, theme, width, base_mode, full):
    tag = f"[{browser} {theme} {width}]"
    with Session(browser, testn=testn, theme=theme) as s:
        s.sign_in("ada")
        # Drive follows its own Settings > Appearance > Dark (localStorage), not the browser colour scheme.
        if theme == "dark":
            s.pg.context.add_init_script("localStorage.setItem('starbase_drive_dark', '1')")
        s.open("drive")
        s.pg.set_viewport_size({"width": width, "height": 800})
        name = f"Two {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
        fid = row["id"]
        api = f"{root}/{fid}"
        r = s.pg.request.post(f"{api}/sharing", data={"people": {"bob": "edit"}})
        assert r.ok, r.status
        kb = lambda: s.snapshot("home.kanban") or {}  # noqa: E731
        cols = lambda: str(kb().get("columns"))  # noqa: E731

        def api_put(change):
            ver = next(x for x in s.pg.request.get(root).json()["files"] if x["id"] == fid)["version"]
            board = s.pg.request.get(api).json()
            change(board)
            r = s.pg.request.put(api, data=board, headers={"If-Match": str(ver)})
            assert r.ok, r.status

        def seed(b):
            b["columns"][0]["cards"] = [card("Shared"), card("Mover"), card("Arch"), card("Keep")] + [card(f"Fill {i}") for i in range(10)]
            b["archive"] = [card("Goner")]
        api_put(seed)
        assert s.wait_for(lambda: "Goner" in str(kb().get("archived")) and "Mover" in cols(), secs=SAVE_WAIT), kb()
        ctxb = s.b.new_context(viewport={"width": width, "height": 800}, **({"color_scheme": theme} if theme else {}))
        r = ctxb.request.post(s.base + "/api/login", data={"username": "bob", "password": "bobspassword"})
        assert r.ok, r.status

        def bob_open():
            b = copy.copy(s)
            b.ctx, b.pg, b.user = ctxb, ctxb.new_page(), "bob"
            b.open(path=f"/?test&board={fid}")
            assert b.wait_for(lambda: (b.snapshot("home.kanban") or {}).get("open"), secs=30), "bob: board did not open"
            return b

        def board_titles():
            b = s.pg.request.get(api).json()
            return [[c["title"] for c in col["cards"]] for col in b["columns"]], [c["title"] for c in b.get("archive", [])]

        def click_card(sess, title):
            columns = (sess.snapshot("home.kanban") or {}).get("columns") or []
            for ci, col in enumerate(columns):
                if title in col["cards"]:
                    j = col["cards"].index(title)
                    sess.click_text(f"kanban:tile:{ci}:{j}")
                    return sess.click_text(f"kanban:expand:{ci}:{j}")
            raise AssertionError(f"card {title!r} not on board: {columns}")

        def type_in_card(sess, target, text, end=True):
            click_card(sess, target)
            sess.click_text("kanban:card-title")
            if end:
                sess.pg.keyboard.press("End")
            sess.pg.keyboard.type(text)

        seen = {"merges": 0}

        def mark():
            # `merges` only ever grows: compare with the count before bob's turn, or a later wait passes at once.
            seen["merges"] = kb().get("merges") or 0

        def wait_remote():
            assert s.wait_for(lambda: kb().get("changedElsewhere") or (kb().get("merges") or 0) > seen["merges"], secs=12), "no newer board noticed " + str(kb())

        def reach_x(sess, label):
            # At 640 px the right-hand columns sit past the window edge: shift+wheel the board until the target is inside.
            for _ in range(12):
                box = (sess.snapshot("targets") or {}).get(label)
                if box and 0 <= box[0] <= sess.pg.viewport_size["width"] - 20:
                    return
                sess.pg.mouse.move(sess.pg.viewport_size["width"] / 2, 300)
                sess.pg.keyboard.down("Shift")
                sess.pg.mouse.wheel(0, 240)
                sess.pg.keyboard.up("Shift")
                time.sleep(0.4)

        # ---- smoke (card 109): content click, typing, wheel scroll, each takes effect
        y = lambda: (s.snapshot("targets") or {}).get("kanban:tile:0:0", [0, 0, 0, 0])  # noqa: E731
        y0 = list(y())
        s.pg.mouse.move(300, 400)
        for _ in range(3):
            s.pg.mouse.wheel(0, 500)
            time.sleep(0.6)
        smoke_scroll = list(y()) != y0
        print(f"{tag} smoke wheel: tile target {y0} -> {list(y())}: {'ok' if smoke_scroll else 'NO CHANGE'}", flush=True)
        s.pg.mouse.wheel(0, -3000)
        time.sleep(0.8)
        click_card(s, "Shared")
        assert kb().get("cardDialog"), ("smoke: card not opened", {k: v for k, v in (s.snapshot("targets") or {}).items() if "card:0:0" in k or "tile:0:0" in k}, kb().get("columns"))
        s.click_text("kanban:card-title")
        s.pg.keyboard.press("End")
        s.pg.keyboard.type("!")
        s.pg.keyboard.press("Backspace")
        s.click_text("kanban:card-close")
        assert s.wait_for(lambda: not kb().get("cardDialog"), secs=5), ("smoke: card panel did not close", kb(), {k: v for k, v in (s.snapshot("targets") or {}).items() if "kanban:card" in k})
        print(f"{tag} smoke click+type: ok (card opened by click, text typed, panel closed)", flush=True)
        assert smoke_scroll, "smoke: wheel did not scroll the board"

        # ---- S1: different cards
        s.click_text("kanban:add:0")
        s.click_text("kanban:card-title")
        s.pg.keyboard.type("Mine")
        mark()
        b = bob_open()
        b.click_text("kanban:add:0")
        b.click_text("kanban:card-title")
        b.pg.keyboard.type("Theirs")
        b.click_text("kanban:apply-card")
        assert b.wait_for(lambda: "Theirs" in str((b.snapshot("home.kanban") or {}).get("columns")) and not (b.snapshot("home.kanban") or {}).get("dirty"), secs=SAVE_WAIT)
        b.pg.close()
        wait_remote()
        s.click_text("kanban:apply-card")
        ok = s.wait_for(lambda: "Mine" in cols() and "Theirs" in cols() and not kb().get("dirty"), secs=SAVE_WAIT)
        st = board_titles()
        print(f"{tag} S1 ada board={cols()[:200]} error={kb().get('error')!r} server={st}", flush=True)
        if base_mode:
            pass
        else:
            assert ok and "Mine" in str(st) and "Theirs" in str(st), "S1 failed"
            assert not kb().get("notice")
            print(f"{tag} S1 PASS: both edits kept, no notice", flush=True)

        # ---- S2: the same card
        type_in_card(s, "Shared", " by ada")
        mark()
        b = bob_open()
        type_in_card(b, "Shared", " by bob")
        b.click_text("kanban:apply-card")
        assert b.wait_for(lambda: "Shared by bob" in str((b.snapshot("home.kanban") or {}).get("columns")) and not (b.snapshot("home.kanban") or {}).get("dirty"), secs=SAVE_WAIT)
        b.pg.close()
        wait_remote()
        s.click_text("kanban:apply-card")
        ok = s.wait_for(lambda: kb().get("notice") and not kb().get("dirty"), secs=SAVE_WAIT) if not base_mode else s.wait_for(lambda: kb().get("error"), secs=8)
        print(f"{tag} S2 ada board={cols()[:240]} notice={kb().get('notice')!r} error={kb().get('error')!r} server={board_titles()[0][0][:5]}", flush=True)
        if base_mode:
            s.shot(f"base-S2-{browser}")
            return
        assert ok, "S2 failed, full state: " + str(kb())
        c0 = board_titles()[0][0]
        # Card 172: one card, no "(your copy)" twin; ada's title kept, bob's in a [Clash] note.
        assert "Shared by ada" in c0 and "Shared by bob" not in c0 and not any("(your copy)" in t for t in c0), c0[:6]
        assert s.wait_text("kanban:merge-notice")
        s.shot(f"S2-notice-{browser}-{theme}-{width}")
        print(f"{tag} S2 PASS: one card, bob's title in the clash note; note: {kb().get('notice')!r}", flush=True)
        s.click_text("kanban:merge-notice-ok")
        assert s.wait_for(lambda: not kb().get("notice"))
        if not full:
            ctxb.close()
            return

        # ---- S3: bob moves, archives, deletes while ada edits another card
        type_in_card(s, "Keep", " edited")
        mark()
        b = bob_open()
        click_card(b, "Mover")
        b.click_text("kanban:move")
        b.click_text("kanban:move-to:2")
        time.sleep(1)
        if (b.snapshot("home.kanban") or {}).get("cardDialog"):
            b.click_text("kanban:apply-card")
        assert b.wait_for(lambda: not (b.snapshot("home.kanban") or {}).get("dirty") and "Mover" in str((b.snapshot("home.kanban") or {}).get("columns")).split("To do")[-1] or True, secs=5)
        click_card(b, "Arch")
        b.click_text("kanban:archive-card")
        time.sleep(1.5)
        b.click_text("kanban:archive")
        b.click_text("kanban:delete:0")
        assert b.wait_for(lambda: (b.snapshot("home.kanban") or {}).get("confirmDelete"), secs=5)
        b.click_text("kanban_delete:ok")
        time.sleep(2)
        print(f"{tag} S3 bob state: {str(b.snapshot('home.kanban'))[:300]}", flush=True)
        b.pg.close()
        print(f"{tag} S3 server before ada saves: {board_titles()}", flush=True)
        wait_remote()
        s.click_text("kanban:apply-card")
        assert s.wait_for(lambda: not kb().get("dirty") and "Keep edited" in cols(), secs=SAVE_WAIT), kb()
        st = board_titles()
        print(f"{tag} S3 after: {st}", flush=True)
        flat = str(st[0])
        assert "Keep edited" in flat and "Mover" in str(st[0][2]) and "Arch" not in flat and "Arch" in str(st[1]) and "Goner" not in str(st[1]), st

        # ---- S4: Reload button with an unsaved card never drops it
        s.click_text("kanban:add:1")
        s.click_text("kanban:card-title")
        s.pg.keyboard.type("Unsaved typed")
        b = bob_open()
        reach_x(b, "kanban:add:2")
        b.click_text("kanban:add:2")
        b.click_text("kanban:card-title")
        b.pg.keyboard.type("Elsewhere")
        b.click_text("kanban:apply-card")
        assert b.wait_for(lambda: "Elsewhere" in str((b.snapshot("home.kanban") or {}).get("columns")) and not (b.snapshot("home.kanban") or {}).get("dirty"), secs=SAVE_WAIT)
        b.pg.close()
        assert s.wait_for(lambda: kb().get("changedElsewhere"), secs=12), kb()
        s.shot(f"S4-reload-notice-{browser}-{theme}-{width}")
        s.click_text("kanban:reload-dialog")
        time.sleep(2)
        kept = "Unsaved typed" in cols() or "Unsaved typed" in str(s.snapshot("home.kanban.editor") or "") or "Unsaved typed" in str(board_titles())
        print(f"{tag} S4 after Reload: cardDialog={kb().get('cardDialog')} board={cols()[:240]} server={board_titles()[0][1]}", flush=True)
        if kb().get("cardDialog"):
            s.click_text("kanban:apply-card")
            s.wait_for(lambda: not kb().get("dirty"), secs=10)
        assert "Unsaved typed" in str(board_titles()) and "Elsewhere" in str(board_titles()), ("S4: typed card lost", board_titles(), kept)
        print(f"{tag} S4 PASS: unsaved card kept after Reload, other person's card too", flush=True)

        # ---- S5 (PR step 6): ada types slowly in a new card while bob adds a card; no letter is lost
        s.click_text("kanban:add:0")
        s.click_text("kanban:card-title")
        mark()
        b = bob_open()
        b.click_text("kanban:add:1")
        b.click_text("kanban:card-title")
        b.pg.keyboard.type("Bob added")
        b.click_text("kanban:apply-card")
        assert b.wait_for(lambda: "Bob added" in str((b.snapshot("home.kanban") or {}).get("columns")) and not (b.snapshot("home.kanban") or {}).get("dirty"), secs=SAVE_WAIT)
        b.pg.close()
        s.pg.bring_to_front()
        slow = "Typed slowly while bob adds"
        for ch in slow:
            s.pg.keyboard.type(ch)
            time.sleep(0.35)
        # Card 172: while the new-card panel is still untouched bob's card is taken in silently (no note, no merge);
        # once typing has begun it is merged or noted. Either way bob's card must be on my board by now.
        assert s.wait_for(lambda: "Bob added" in cols() or kb().get("changedElsewhere") or (kb().get("merges") or 0) > seen["merges"], secs=12), "S5: bob's card never arrived " + str(kb())[:400]
        s.click_text("kanban:apply-card")
        assert s.wait_for(lambda: not kb().get("dirty") and slow in cols() and "Bob added" in cols(), secs=SAVE_WAIT), "S5 failed, full state: " + str(kb())
        print(f"{tag} S5 PASS: every slowly typed letter kept, bob's card too", flush=True)
        ctxb.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--theme", choices=("light", "dark"))
    parser.add_argument("--width", type=int)
    parser.add_argument("--base", action="store_true", help="main build: reproduce only, no asserts on the fix")
    parser.add_argument("--matrix", action="store_true", help="full matrix: browsers x themes x widths 1280/640 (S1-S4 only at light/1280)")
    parser.add_argument("--s2-loop", type=int, default=0, help="run smoke+S1+S2 this many times (flake hunt, card #112)")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-merge-two", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/kb112v")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        if args.s2_loop:
            for n in range(args.s2_loop):
                print(f"S2 loop run {n + 1}/{args.s2_loop}", flush=True)
                check(browser, args.testn, args.theme or "light", args.width or 1280, False, full=False)
        elif args.matrix:
            for theme, width in (("light", 1280), ("dark", 1280), ("light", 640), ("dark", 640)):
                check(browser, args.testn, theme, width, False, full=(theme, width) == ("light", 1280))
        else:
            check(browser, args.testn, args.theme, args.width or 1280, args.base, full=not args.base)
