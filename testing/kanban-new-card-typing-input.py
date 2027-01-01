#!/usr/bin/env python3
"""Kanban: what is typed right after "+" is the title of the new card, in every column, and is there after a reload.

Only a browser shows this: the letters come from the page's own key events, which go another way once a text box has the
cursor, and they arrive before the window was drawn. No waiting between the click and the first letter.
Also: letters typed over a card that was there already change nothing until somebody clicks into it.

Run:  kanban-new-card-typing-input.py --testn N [--browser chromium|firefox]
"""
import argparse
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

OLD = "Paint the fence"


def check(browser, testn):
    bad = []

    def rec(what, ok, seen=""):
        print(f"{'PASS' if ok else 'FAIL'} {browser}: {what} {seen}", flush=True)
        if not ok:
            bad.append(what)

    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in()
        made = s.pg.request.post(f"{s.base}/api/new?kind=board&name=Jobs-{uuid4().hex[:6]}&folder=&token=nc{uuid4().hex[:10]}")
        assert made.status == 201, (made.status, made.text()[:200])
        board = made.json()["id"]
        api = f"{s.base}/api/files/{board}"
        got = s.pg.request.get(api)
        data = got.json()
        data["columns"][0]["cards"] = [{"title": OLD, "number": None, "description": "", "label": "", "due": "", "checklist": []}]
        row = next(r for r in s.pg.request.get(f"{s.base}/api/files").json()["files"] if r["id"] == board)
        put = s.pg.request.put(api, data=data, headers={"If-Match": row["version"]})
        assert put.ok, (put.status, put.text()[:200])

        kanban = lambda key: s.snapshot(f"home.kanban.{key}")
        stored = lambda: [[c["title"] for c in col["cards"]] for col in s.pg.request.get(api).json()["columns"]]
        title = lambda: (kanban("cardEdit") or {}).get("title")

        def load():
            s.open("drive", path=f"/?test=&board={board}")
            s.need_text("kanban:card:0:0", 60)

        def click_and_type(name, text):
            """The letters follow the release of the button at once."""
            s.need_text(name)
            x, y = s.snapshot("targets")[name][:2]
            s.pg.mouse.move(x, y)
            s.pg.wait_for_timeout(300)
            s.pg.mouse.down()
            s.pg.mouse.up()
            s.pg.keyboard.type(text)
            assert s.wait_for(lambda: kanban("cardDialog"), 10), f"{name} opened no card"
            s.pg.wait_for_timeout(500)

        load()
        want = [[OLD]] + [[] for _ in data["columns"][1:]]
        for i in range(len(want)):
            text = f"Buy milk {i + 1}"
            click_and_type(f"kanban:add:{i}", text)
            rec(f"column {i + 1}: every letter is in the title", title() == text, repr(title()))
            if i == 0:
                s.shot(f"{browser}-typed")
            want[i].append(text)
            if i == 1:
                # Left open: it saves by itself, then the page is loaded again.
                rec("saved without Done", bool(s.wait_for(lambda: stored() == want and kanban("cardSave") == "All changes saved", 15)), stored())
                load()
            else:
                s.click_text("kanban:card-done")
        rec("all on the server", bool(s.wait_for(lambda: stored() == want, 15)), stored())
        load()
        s.shot(f"{browser}-reloaded")
        there = s.wait_text("kanban:expand:0:1", 5)
        if there:
            s.click_text("kanban:expand:0:1")
        rec("the title after a reload", there and title() == "Buy milk 1", repr(title()))
        if there:
            s.click_text("kanban:card-done")

        click_and_type("kanban:expand:0:0", "xyz")
        rec("a card that was there keeps its title", title() == OLD, repr(title()))
        # The same reading does see letters after a click into the title.
        s.click_text("kanban:card-title")
        s.pg.keyboard.press("End")
        s.pg.keyboard.type(" white")
        rec("and takes letters after a click", bool(s.wait_for(lambda: title() == OLD + " white", 5)), repr(title()))
    return bad


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-new-card-typing", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-briefs/s101k/shots")))
    failed = [f for b in ((args.browser,) if args.browser else ("chromium", "firefox")) for f in check(b, args.testn)]
    print("RESULT", "FAIL" if failed else "PASS", flush=True)
    sys.exit(bool(failed))
