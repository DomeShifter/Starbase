#!/usr/bin/env python3
# Last updated: 2026-11-29T13:17:32Z
"""Real-input check: the FIRST edit in a NEW spreadsheet can be undone, and Ctrl+Z with nothing to undo shows no dialog
and eats no keys (sheets-first-undo PR). Keys are typed with xdotool at 100 ms, never set through the hook.
Run:  sheets-first-undo-input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Steps, for each first edit ("hello", "=SUM(1,2)"): open a new spreadsheet, click a cell, type, Enter, wait until the file
is on the server (?file= in the address), Ctrl+Z: the cell is empty again. Ctrl+Z twice more (nothing left to undo):
no "Nothing to undo" text on screen; then typing "after" + Enter lands in the cell (the keyboard still works)."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/sfu", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def typed(text):
    subprocess.run(["xdotool", "type", "--delay", "100", text], check=True)
    time.sleep(0.3)


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    for i, first in enumerate(("hello", "=SUM(1,2)")):
        S.open("sheets")  # no ?file=: a new spreadsheet, not on the server until its first edit
        S.click_xy(400, 330)
        empty = S.snapshot("cell")
        typed(first); S.key("Return"); S.key("Up")
        filled = S.snapshot("cell")
        rec(f"{first}: typed", filled != empty, str(filled)[:120])
        on_server = S.wait_for(lambda: "file=" in S.pg.url, secs=20)
        rec(f"{first}: file created on the server", on_server, S.pg.url[-40:])
        time.sleep(2)  # live editing joins and sends the edit
        S.key("ctrl+z", settle=1.5)
        rec(f"{first}: first edit undone", S.wait_for(lambda: S.snapshot("cell") == empty, secs=8), str(S.snapshot("cell"))[:120])
        S.key("ctrl+z", settle=1.0); S.key("ctrl+z", settle=1.0)
        body = S.pg.evaluate("JSON.stringify(window.starsheets ? 1 : 0)") and str(S.snapshot())
        rec(f"{first}: no 'Nothing to undo' dialog", "Nothing to undo" not in body)
        S.shot(f"{br}-first-undo-{i}-after-undo")
        S.click_xy(400, 330)
        typed("after"); S.key("Return"); S.key("Up")
        now = S.snapshot("cell")
        rec(f"{first}: keyboard still works", now != empty and "after" in str(now), str(now)[:120])
        S.key("ctrl+z", settle=1.5)
        rec(f"{first}: that edit is undone too", S.wait_for(lambda: S.snapshot("cell") == empty, secs=8))
        S.key("ctrl+y", settle=1.5)
        rec(f"{first}: and redone", S.wait_for(lambda: "after" in str(S.snapshot("cell")), secs=8))
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
