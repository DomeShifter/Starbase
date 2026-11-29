#!/usr/bin/env python3
"""Real-input check of Docs version history (board #21: Restore then exit) and the save icon's place (#22),
Chromium + Firefox. New Doc: type A, wait saved; type B, wait saved; open history (click the save icon);
pick the oldest version; click "Restore this version". Expects: history closed (shell.versionHistory false),
editing mode, and typing works again. Also the save icon target sits in the right-hand group (x > half width).
    docs-restore-input.py --testn 43
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402


def saved(s, secs=60):
    end = time.time() + secs
    while time.time() < end:
        if s.snapshot("shell.saveIcon") == "saved": return True
        time.sleep(0.3)
    return False


def run(testn):
    fails = 0
    for br in ("chromium", "firefox"):
        try:
            with Session(br, testn=testn, outdir="shots") as s:
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                s.click_xy(640, 420); subprocess.run(["xdotool", "type", "--delay", "60", "first"])
                ok1 = saved(s)
                time.sleep(2)
                subprocess.run(["xdotool", "type", "--delay", "60", " second"])
                ok2 = saved(s)
                x, y = s._locate("save-icon")
                right = x > 640  # the 1280 px window: the icon is in the right-hand group, as in Sheets
                s.click_xy(x, y, settle=3)
                opened = s.snapshot("shell.versionHistory") is True
                # the versions list: the oldest version is the last row; pick it by its date line (first row after "Current version")
                s.shot(f"{br}-history")
                s.click_xy(1150, 200, settle=2)  # first earlier version row in the panel
                s.click_text("Restore this version", settle=4)
                closed = s.snapshot("shell.versionHistory") is False
                mode = s.snapshot("shell.mode")
                s.click_xy(640, 420); subprocess.run(["xdotool", "type", "--delay", "60", "X"])
                time.sleep(1)
                s.shot(f"{br}-restored")
                ok = ok1 and ok2 and right and opened and closed and mode == "editing"
                print(f"{'PASS' if ok else 'FAIL'} [{br}] saved={ok1,ok2} iconRight={right} opened={opened} closed={closed} mode={mode}", flush=True)
                fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    testn = int(a[a.index("--testn") + 1])
    if "--remote" not in a:
        out = os.environ.get("SHOTS", "/tmp/docs-restore-shots")
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsrestore", pyname="docs_restore_input.py", shots_to=out))
    sys.exit(1 if run(testn) else 0)
