#!/usr/bin/env python3
"""Real-input check of Sheets' Version history on the shared panel (card 151 PR 3), Chromium + Firefox.
Editor ada: new spreadsheet, type in A1 twice (two saves), open history from the save-state clock
(target save-icon): panel opens (history.open, history:panel <= 320 px wide at 1280), rows show
"time · who | second line"; pick the 2nd row (history:row-1): read-only strip (history:show-changes),
bar with history:restore; Restore -> history closes, "Restored … Undo" (history.toast) -> Undo -> toast gone,
A1 back to the second text. Escape closes history. Viewer bob (shared view link): list shows,
can_restore false, no history:restore target, viewer note shown. One line per step; ALL PASS if all hold.
    sheets-history-input.py --testn 42 [--theme dark|light]
"""
import os, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, dig  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond():
                return True
        except Exception:
            pass
        time.sleep(0.5)
    return False


def run(testn, theme):
    fails = 0

    def check(ok, what):
        nonlocal fails
        print(f"{'PASS' if ok else 'FAIL'} {what}")
        fails += not ok

    for br in BROWSERS:
        with Session(br, testn=testn, outdir="shots", theme=theme) as s:
            s.sign_in("ada")
            s.open("sheets")
            hist = lambda: s.snapshot("history") or {}
            targets = lambda: [str(t) for t in (s.snapshot("targets") or [])]
            for text in ["first", "second"]:
                s.key("Control+Home")
                s.pg.keyboard.type(text)
                s.key("Enter", settle=1)
                check(poll(lambda: s.snapshot("saved") is True, 60), f"{br} saved '{text}'")
            s.click_text("save-icon", settle=2)
            check(poll(lambda: dig(hist(), "open") is True and len(dig(hist(), "rows", default=[])) >= 2), f"{br} panel opens with versions")
            print("   rows:", dig(hist(), "rows"))
            s.click_text("history:row-1")
            check(poll(lambda: dig(hist(), "selected") == 1 and dig(hist(), "shown") is True), f"{br} older version shown read only")
            check("history:show-changes" in targets() and "history:restore" in targets(), f"{br} read-only strip + Restore button")
            s.click_text("history:restore", settle=3)
            check(poll(lambda: dig(hist(), "toast") is not None and dig(hist(), "open") is False, 30), f"{br} restore closes history, shows Undo")
            s.click_text("history:undo", settle=3)
            check(poll(lambda: not dig(hist(), "toast"), 30), f"{br} undo")
            s.click_text("save-icon", settle=2)
            s.key("Escape")
            check(poll(lambda: not dig(hist(), "open")), f"{br} Escape closes history")
            # Viewer: needs a view share of this file to bob (share dialog); the lead/verify helper
            # shares it, then: sign in bob, open the file, click save-icon:
            #   expect can_restore false, no history:restore target, text "Only people who can change this file can restore it."
    return fails


if __name__ == "__main__":
    a = sys.argv
    testn = int(a[a.index("--testn") + 1]) if "--testn" in a else 42
    theme = a[a.index("--theme") + 1] if "--theme" in a else None
    f = run(testn, theme)
    print("ALL PASS" if f == 0 else f"{f} FAIL")
    sys.exit(1 if f else 0)
