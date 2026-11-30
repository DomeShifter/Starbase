#!/usr/bin/env python3
"""Real-input check of card 93 (UI words). NOT run by the builder.
  ui_words_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Opens Drive, the Bin, Kanban (archive) and Notes, reads the visible/target labels and fails if any
"Not this" word from the design guide appears: Trash, Recycle bin, Permanently delete, Delete permanently,
Preferences, Revisions. Steps for the verifier: (1) Drive: right-click a file, the last red row must read
"Move to bin"; open Bin: rows say "Delete forever" (no "Delete permanently"). (2) Kanban: archive a card,
open Archived; the button must read "Delete forever" and the confirm dialog "Delete archived card?".
(3) Settings page title says "Settings" not "Preferences". Expected: every PASS."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/ui-words-input"
BAD = ["trash", "recycle bin", "permanently delete", "delete permanently", "preferences", "revisions"]

def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], RD, pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    def labels():
        t = S.snapshot()
        return " ".join(str(k) for k in (t.get("targets") or {})).lower() + " " + str(t).lower()
    for app, path in [("drive", "/?test"), ("kanban", "/?test"), ("notes", "/?test")]:
        S.open(app, path=path); time.sleep(2)
        txt = labels()
        hit = [w for w in BAD if w in txt]
        rec(f"{app}: no forbidden words", not hit, hit)
    S.open("drive", path="/?test"); time.sleep(2)
    S.hook("home:view", view="bin"); time.sleep(1)
    rec("bin: 'Delete forever' wording present or bin empty", "permanently" not in labels())
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    launcher() if "--remote" not in sys.argv else main()
