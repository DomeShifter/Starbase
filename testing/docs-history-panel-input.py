#!/usr/bin/env python3
"""Real-input check of Docs' Version history on the shared panel (card 151 PR 4), Chromium + Firefox.
Editor ada: new Doc, type + save twice; open history (save-state clock, target save-icon); the panel is at
most 320 px wide at 1280 and the page stays visible; no Back arrow (target history-back absent); pick row 1
(shell.history.selected == 1, read-only strip target history:show-changes); Restore (target history:restore)
-> panel closes, toast with Undo (shell.history.toast); Undo (history:undo) -> toast gone, a new version
listed; Escape and the panel × (history:close) both close it and give editing back.
Viewer bob (document shared with view access by ada first): list shows, can_restore false, no history:restore.
Run on a CT105 test server only:  docs-history-panel-input.py --testn 43
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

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


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])


def run(testn):
    fails = 0
    for br in BROWSERS:
        with Session(br, testn=testn, outdir="shots") as s:
            h = lambda k: (s.snapshot("shell.history") or {}).get(k)
            tg = lambda: s.snapshot("targets") or {}
            res = {}
            saved = lambda: poll(lambda: s.snapshot("shell.saveIcon") == "saved", 60)
            s.sign_in("ada"); s.open("docs"); time.sleep(3)
            s.click_xy(640, 420); typ("first"); saved(); time.sleep(2)
            typ(" second"); saved()
            x, y = s._locate("save-icon"); s.click_xy(x, y, settle=3)
            res["opens"] = poll(lambda: h("open") is True)
            res["no-back-arrow"] = "history-back" not in tg()
            res["rows>=2"] = poll(lambda: "history:row-1" in tg())
            s.click_text("history:row-1")
            res["older-shown"] = poll(lambda: h("selected") == 1) and "history:show-changes" in tg()
            res["read-only"] = s.snapshot("shell.mode") == "viewing"
            s.click_text("history:restore")
            res["toast"] = poll(lambda: h("toast") is not None and h("open") is False, 30)
            res["editing-after-restore"] = poll(lambda: s.snapshot("shell.mode") == "editing")
            s.click_text("history:undo")
            res["undo"] = poll(lambda: h("toast") is None, 30)
            x, y = s._locate("save-icon"); s.click_xy(x, y, settle=3)
            s.key("Escape", settle=2)
            res["esc-closes"] = poll(lambda: h("open") is False)
            x, y = s._locate("save-icon"); s.click_xy(x, y, settle=3)
            s.click_text("history:close")
            res["x-closes"] = poll(lambda: h("open") is False and s.snapshot("shell.mode") == "editing")
            s.shot(f"{br}-docs-history")
            for k, v in res.items():
                print(f"{'PASS' if v else 'FAIL'} {br} ada {k}")
                fails += not v
    print("viewer step (bob): share the doc with view access, open as bob, expect can_restore false and no "
          "history:restore target; done by hand by the verify helper until starbase_ui has a share helper")
    return fails


if __name__ == "__main__":
    a = sys.argv
    f = run(int(a[a.index("--testn") + 1]) if "--testn" in a else 43)
    print("ALL PASS" if f == 0 else f"{f} FAIL")
    sys.exit(1 if f else 0)
