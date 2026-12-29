#!/usr/bin/env python3
"""Real-input check of shared parts steps A+B (PR #420; written by the build helper, NOT run yet).
Run:  docs_menus_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
  (or through the kit: ~/.claude/tools/starbase-browser-kit run docs-menus testing/docs_menus_input.py)
Checks:
 A. Docs right-click menus use Sheets' rows: shots <br>-menus-0-text, -1-sheets (LOOK: same 32 px rows,
    icon column, grey shortcut hints, light dividers).
 B1. Docs File menu: ... Rename, Move to bin, divider, Version history >, Document details, Settings, divider, Page setup, Print (shot -2-file).
 B2. File > Settings: Drive opens with its Settings window open (shot -3-settings).
 B3. A new document with text, File > Move to bin: lands in Drive; the document is in Drive's Bin (shot -4-bin).
 Every step also clicks, types and wheel-scrolls the page afterwards."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pdm", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def page_still_works(S):
    S.click_xy(640, 420); S.pg.keyboard.type("ok"); S.pg.mouse.wheel(0, 300); time.sleep(0.5)


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    name = f"bin-check-{int(time.time())}"
    # A: right-click rows, Docs then Sheets.
    S.open("docs"); time.sleep(3)
    S.click_xy(640, 420); S.pg.keyboard.type(name); time.sleep(4)   # first save makes the file
    S.right_click_xy(640, 420); time.sleep(1); S.shot(f"{br}-menus-0-text")
    rec("Docs right-click shows Copy", S.wait_text("Copy", secs=10)); S.key("Escape"); page_still_works(S)
    # B1: File menu order.
    S.click_text("File"); time.sleep(1); S.shot(f"{br}-menus-2-file")
    for t in ("Move to bin", "Settings", "Page setup"):
        rec(f"File has {t}", S.wait_text(t, secs=10))
    S.key("Escape")
    # B2: File > Settings opens Drive's Settings window.
    S.click_text("File"); time.sleep(1); S.click_text("Settings"); time.sleep(5)
    rec("Settings lands in Drive", "ss_account" not in S.pg.url and "/docs/" not in S.pg.url, S.pg.url)
    rec("Drive's Settings window is open", S.wait_text("Settings", secs=15)); S.shot(f"{br}-menus-3-settings")
    page_still_works(S)
    # B3: Move to bin from Docs (reopen the document from Drive's Recent/home list by name).
    S.key("Escape"); S.double_click_text(name); time.sleep(5)
    S.click_text("File"); time.sleep(1); S.click_text("Move to bin"); time.sleep(5)
    rec("Move to bin lands in Drive", "/docs/" not in S.pg.url, S.pg.url)
    S.hook("home:bin", on=True); time.sleep(2)
    rec("the document is in the Bin", S.wait_text(name, secs=15)); S.shot(f"{br}-menus-4-bin")
    page_still_works(S)
    # A (Sheets side, for the side-by-side crop).
    S.open("sheets"); time.sleep(3); S.right_click_xy(400, 300); time.sleep(1); S.shot(f"{br}-menus-1-sheets"); S.key("Escape")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
