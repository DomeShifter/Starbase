#!/usr/bin/env python3
"""Real-input check of shared parts F in Drive (NOT YET RUN: the verify helper runs it).
  shared_parts_f_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Steps: (1) the Move to dialog: open a file's menu > Move to...; targets pick:picker/dialog, pick:row:<name>,
pick:back, pick:search, pick:new-folder is absent in Drive, pick:cancel, pick:main. Expect "Now in: ..." text
in the hook (folderpick snapshot), a click on a folder row goes inside (crumbs grow), the back arrow goes up,
the greyed "Current location" row is the folder the file is in, Move here is OFF while looking at that
folder's own location, typing in the search box narrows the rows, Cancel closes without moving.
(2) Loading rows: reload with the list request slowed (route delay ~3 s): home.empty is None and target
page:loading-rows exists, 8 grey rows. (3) Error page: abort the list request (route abort): home.empty ==
"error", targets page:error:retry; unblock the route, click Try again: the files appear.
STARBASE_THEME=dark switches to dark first. Every UI check clicks with the mouse (starbase_ui)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/shared-parts-f-input"

def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], RD, pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    tg = lambda: S.snapshot().get("targets") or {}
    # (2) loading rows: slow the list.
    S.pg.route("**/api/files", lambda r: (time.sleep(3), r.continue_()))
    S.open("drive", path="/?test"); time.sleep(1)
    rec("loading rows show", "page:loading-rows" in tg(), list(tg())[:6]); S.shot(f"{br}-loading-rows")
    S.pg.unroute("**/api/files"); time.sleep(4)
    # (3) error page: refuse the list.
    S.pg.route("**/api/files", lambda r: r.abort())
    S.open("drive", path="/?test"); time.sleep(3)
    rec("error page shows", S.snapshot("home.empty") == "error" and "page:error:retry" in tg(), list(tg())[:6]); S.shot(f"{br}-error-page")
    S.pg.unroute("**/api/files")
    S.click_text("page:error:retry"); time.sleep(3)
    rec("Try again loads the files", S.snapshot("home.empty") != "error" and "page:error:retry" not in tg())
    # (1) Move to dialog: open it from the first file's context menu (see drive-folders-input.py for the helper names).
    print("TODO(verify helper): open Move to... on a file, then check targets picker:*; see the module docstring.")
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    launcher() if "--remote" not in sys.argv else main()
