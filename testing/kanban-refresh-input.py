#!/usr/bin/env python3
"""Verify Kanban keeps its board in the address (F5, pasted link, Back) and follows outside changes."""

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
        name = f"Refresh {uuid4().hex[:6]}"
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

        # 57: F5, a pasted link (same URL loaded fresh) and Back/Forward reopen the same board.
        assert kb().get("urlBoard") == row["id"]
        s.pg.reload()
        assert s.wait_for(lambda: kb().get("open") and kb().get("id") == row["id"]), "F5 lost the board"
        url = s.pg.url
        s.pg.goto(s.base + "/?test")
        assert s.wait_for(lambda: not kb().get("open")), "drive page expected"
        s.pg.goto(url)
        assert s.wait_for(lambda: kb().get("open") and kb().get("id") == row["id"]), "pasted link lost the board"
        s.pg.go_back()
        assert s.wait_for(lambda: not kb().get("open")), "Back should leave the board"
        s.pg.go_forward()
        assert s.wait_for(lambda: kb().get("open") and kb().get("id") == row["id"]), "Forward lost the board"

        def put(title):
            """What starbase-board.py does: PUT the whole board with If-Match."""
            ver = next(r for r in s.pg.request.get(root).json()["files"] if r["id"] == row["id"])["version"]
            board = s.pg.request.get(api).json()
            board["columns"][0]["cards"].append(
                {"title": title, "number": None, "description": "", "label": "", "due": "", "checklist": []})
            r = s.pg.request.put(api, data=board, headers={"If-Match": str(ver)})
            assert r.ok, r.status

        # 58: an outside change shows within 10 s, no reload, no local edit.
        put("From outside")
        assert s.wait_for(lambda: "From outside" in str(kb().get("columns")), secs=10), "no live refresh"
        assert kb().get("reloads", 0) >= 1 and not kb().get("changedElsewhere")

        # 58: one request per 5 s while visible, none while the tab is hidden behind another one.
        hits = []
        s.pg.on("request", lambda r: hits.append(r.url) if r.url.split("?")[0].endswith("api/files/" + row["id"]) else None)
        s.pg.wait_for_timeout(12000)
        visible = len(hits)
        assert 2 <= visible <= 3, f"visible polling: {visible} requests in 12 s"
        # Xvfb has no window manager, so a second tab never hides the first: make the page report hidden.
        s.pg.evaluate("Object.defineProperty(document,'hidden',{configurable:true,get:()=>true});"
                      "document.dispatchEvent(new Event('visibilitychange'))")
        s.pg.wait_for_timeout(1500)
        hidden_flag = s.pg.evaluate("document.hidden")
        hits.clear()
        s.pg.wait_for_timeout(12000)
        print(f"polling {browser}: visible {visible}/12s, hidden(document.hidden={hidden_flag}) {len(hits)}/12s", flush=True)
        assert not hidden_flag or not hits, "hidden tab polled"
        s.pg.evaluate("delete document.hidden; document.dispatchEvent(new Event('visibilitychange'))")
        s.pg.wait_for_timeout(1000)

        # 58: mid-edit of a card title, an outside change keeps the text and shows the notice.
        s.click_text("kanban:add:0")
        s.click_text("kanban:card-title")
        s.pg.keyboard.type("Typing here")
        put("Second outside")
        assert s.wait_for(lambda: kb().get("changedElsewhere"), secs=10), "notice missing"
        assert s.wait_text("kanban:reload-dialog")
        assert kb().get("cardDialog") and "Second outside" not in str(kb().get("columns"))
        s.shot(f"kanban-notice-{browser}")
        s.click_text("kanban:reload-dialog")
        ok = s.wait_for(lambda: "Second outside" in str(kb().get("columns")) and not kb().get("changedElsewhere"))
        assert ok, str(kb())[:600]
        s.shot(f"kanban-refresh-{browser}")
        print(f"PASS {browser}: F5, pasted link, Back/Forward, live refresh, edit-conflict notice", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-refresh-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/kbr")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
