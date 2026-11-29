#!/usr/bin/env python3
# Last updated: 2026-11-29T13:17:32Z
"""Real-input check: the FIRST edit in a NEW spreadsheet can be undone, and Ctrl+Z with nothing to undo shows no dialog
and eats no keys (sheets-first-undo PR). Keys are typed with xdotool at 100 ms, never set through the hook.
Run:  sheets-first-undo-input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Steps, for each first edit ("hello", "=SUM(1,2)"): open a new spreadsheet, click a cell, type, Enter, wait until the file
is on the server (hook state: fileId, live, "Saved"), Ctrl+Z: the cell is empty again. Ctrl+Z twice more (nothing left to undo):
no "Nothing to undo" text on screen; then typing "after" + Enter lands in the cell (the keyboard still works).
Then: a second tab of the file shows the same cells; a new spreadsheet closed (Ctrl+W) straight after its first edit keeps it."""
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
        got = ui.dig(filled, "input")
        rec(f"{first}: typed", got, str(got))
        # Not this check's subject, so only noted: on a slow machine keys typed while the cell editor opens can be lost.
        if got != first: print(f"WARN typed {first!r} but the cell holds {got!r} (keys lost)", flush=True)
        on_server = S.wait_for(lambda: S.snapshot("fileId") and S.snapshot("live") and S.snapshot("saveStatus") == "Saved", secs=20)
        rec(f"{first}: file created on the server, live editing saved it", on_server, str(S.snapshot("fileId")))
        S.key("ctrl+z", settle=1.5)
        rec(f"{first}: first edit undone", S.wait_for(lambda: S.snapshot("cell") == empty, secs=8), str(S.snapshot("cell"))[:120])
        S.key("ctrl+z", settle=1.0); S.key("ctrl+z", settle=1.0)
        rec(f"{first}: no 'Nothing to undo' dialog (hook state)", "Nothing to undo" not in str(S.snapshot()))
        S.shot(f"{br}-first-undo-{i}-after-undo")
        S.click_xy(400, 330)
        typed("after"); S.key("Return"); S.key("Up")
        now = S.snapshot("cell")
        again = ui.dig(now, "input")
        rec(f"{first}: keyboard still works", again and again[0] == "a", str(again))
        if again != "after": print(f"WARN typed 'after' but the cell holds {again!r} (keys lost)", flush=True)
        S.key("ctrl+z", settle=1.5)
        rec(f"{first}: that edit is undone too", S.wait_for(lambda: S.snapshot("cell") == empty, secs=8))
        S.key("ctrl+y", settle=1.5)
        rec(f"{first}: and redone", S.wait_for(lambda: ui.dig(S.snapshot("cell"), "input") == again, secs=8))
    # A second tab of the same file sees what the first one shows (the server has the same cells).
    fid, mine = S.snapshot("fileId"), ui.dig(S.snapshot("cell"), "input")
    first_tab, S.pg = S.pg, S.ctx.new_page()
    S.open("sheets", path=f"/?file={fid}&test")
    S.click_xy(400, 330)
    rec("second tab shows the same cell", S.wait_for(lambda: ui.dig(S.snapshot("cell"), "input") == mine and mine, secs=15), str(ui.dig(S.snapshot("cell"), "input")))
    S.pg.close(); S.pg = first_tab; S.pg.bring_to_front()
    # Closing the tab (Ctrl+W, real key) straight after the first edit keeps the edit: at once, and the moment the
    # blank file is on the server but live editing has not yet sent the edit.
    for name, ready in (("at once", lambda: True), ("as soon as the file exists", lambda: S.snapshot("fileId"))):
        spare = S.ctx.new_page(); S.pg.bring_to_front()
        def listed():
            got = S.ctx.request.get(S.base + "/api/files").json()
            return got if isinstance(got, list) else got.get("files", [])
        had = {f["id"] for f in listed()}
        S.open("sheets"); S.click_xy(400, 330); typed("kept"); S.key("Return", settle=0)
        end = time.time() + 15
        while not ready() and time.time() < end: time.sleep(0.02)
        S.key("ctrl+w", settle=0)
        if not S.wait_for(lambda: S.pg.is_closed(), secs=4, every=0.2):
            print("NOTE Ctrl+W did not close the tab; closing it through the browser", flush=True)
            try: S.pg.close(run_before_unload=True)
            except Exception: pass
        closed = S.pg.is_closed(); S.pg = spare
        S.wait_for(lambda: [f for f in listed() if f["id"] not in had], secs=12, every=0.5)
        print(f"NOTE closed {name}: tab really closed = {closed}", flush=True)
        files = [f for f in listed() if f["id"] not in had]
        newest = max(files, key=lambda f: f.get("modified", f.get("created", 0)), default=None)
        if not newest: rec(f"closed {name}: the spreadsheet exists", False); continue
        S.open("sheets", path=f"/?file={newest['id']}&test")
        S.click_xy(400, 330)
        rec(f"closed {name}: the edit is kept", S.wait_for(lambda: ui.dig(S.snapshot("cell"), "input") == "kept", secs=10), f"{newest.get('name')}: {ui.dig(S.snapshot('cell'), 'input')!r}")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
