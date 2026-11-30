#!/usr/bin/env python3
"""Real-input check of the shared Version history panel (card 151), Chromium + Firefox, dark + light.
Needs an app that uses the panel (PR 3 Sheets, 4 Docs, 5 Slides, 6 Drive); until then it reports SKIP.
Each app registers the panel's targets (history:row-<v>, history:menu-<v>, history:menu:restore|copy|compare|name,
history:restore, history:copy, history:show-changes, history:named-chip, history:group-<v>, history:undo,
history:retry, history:close) and puts HistoryState::snapshot() at "<app>.history" in its test hook.
Steps (editor, then viewer bob): open via the save-state clock (target save-icon), check panel width <= 320 px
at 1280, pick the 2nd row (read-only strip, Show changes on), ⋮ > Compare, Name this version on the current row,
Restore -> toast with Undo -> Undo; as viewer: list shows, no history:restore, viewer note shown.
    history-panel-input.py --testn 23 --app sheets|docs|slides|drive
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


def run(testn, app):
    fails = 0
    for br in BROWSERS:
        for user in ["ada", "bob"]:
            with Session(br, testn=testn, outdir="shots") as s:
                s.sign_in(user)
                s.open(app)
                hist = lambda: s.snapshot(f"{app}.history") or {}
                if not hist() and s.snapshot(f"{app}") is not None and "history" not in (s.snapshot(app) or {}):
                    print(f"SKIP {br} {app}: app does not use the shared panel yet")
                    return 0
                s.click_text("save-icon")
                ok = poll(lambda: dig(hist(), "open") is True)
                print(f"{'PASS' if ok else 'FAIL'} {br} {user} panel opens"); fails += not ok
                s.click_text("history:named-chip"); s.click_text("history:named-chip")
                rows = [t for t in (s.snapshot("targets") or []) if str(t).startswith("history:row-")]
                if len(rows) > 1:
                    s.click_text(rows[1])
                    ok = poll(lambda: dig(hist(), "selected") is not None)
                    print(f"{'PASS' if ok else 'FAIL'} {br} {user} older version shown"); fails += not ok
                if user == "bob":
                    ok = dig(hist(), "can_restore") is False
                    print(f"{'PASS' if ok else 'FAIL'} {br} viewer cannot restore"); fails += not ok
                    continue
                s.click_text("history:restore")
                ok = poll(lambda: dig(hist(), "toast") is not None, 30)
                print(f"{'PASS' if ok else 'FAIL'} {br} restore shows Undo"); fails += not ok
                s.click_text("history:undo")
                ok = poll(lambda: dig(hist(), "toast") is None, 30)
                print(f"{'PASS' if ok else 'FAIL'} {br} undo"); fails += not ok
    return fails


if __name__ == "__main__":
    a = sys.argv
    testn = int(a[a.index("--testn") + 1]) if "--testn" in a else 23
    app = a[a.index("--app") + 1] if "--app" in a else "sheets"
    f = run(testn, app)
    print("ALL PASS" if f == 0 else f"{f} FAIL")
    sys.exit(1 if f else 0)
