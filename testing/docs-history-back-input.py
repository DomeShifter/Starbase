#!/usr/bin/env python3
"""Real-input check of Docs version history's back arrow (board #21), Chromium + Firefox.
New Doc: type, wait saved; open history (click the save icon); click the panel × (target history:close; the Back arrow is gone, card 151):
expects history closed, mode editing, typing works. Then again with an older version picked, after a
Restore, and with Escape. One line per step; PASS only if all hold.
    docs-history-back-input.py --testn 50
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])


def run(base, testn, rowxy):
    fails = 0
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots") as s:
                res = {}
                saved = lambda: poll(lambda: s.snapshot("shell.saveIcon") == "saved", 60)
                def open_history():
                    x, y = s._locate("save-icon"); s.click_xy(x, y, settle=3)
                    return s.snapshot("shell.dialogs.versionHistory") is True
                def back_to_editing(how, tag):
                    if how == "click":
                        x, y = s._locate("history:close"); s.click_xy(x, y, settle=2)
                    else:
                        s.key("Escape", settle=2)
                    closed = poll(lambda: s.snapshot("shell.dialogs.versionHistory") is False and s.snapshot("shell.mode") == "editing")
                    s.click_xy(640, 250); before = s.snapshot("text") or ""
                    typ("q"); typed = poll(lambda: (s.snapshot("text") or "") != before, 8)
                    res[tag] = closed and typed
                    res[tag + "-text"] = (s.snapshot("text") or "") .startswith(before)
                    s.shot(f"{br}-{tag}")
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                s.click_xy(640, 420); typ("first"); ok1 = saved(); time.sleep(2)
                typ(" second"); ok2 = saved()
                # 1. history on the current version, back arrow by real click
                res["opened1"] = open_history(); back_to_editing("click", "back-current")
                saved()
                # 2. an older version picked, back arrow
                cur = s.snapshot("text") or ""
                res["opened2"] = open_history(); s.click_xy(*rowxy, settle=2)
                res["picked"] = s.snapshot("shell.versions.selected") not in (None, "current")
                back_to_editing("click", "back-older")
                res["current-kept"] = (s.snapshot("text") or "").startswith(cur)
                saved()
                # 3. Escape from history
                res["opened3"] = open_history(); back_to_editing("esc", "esc")
                saved()
                # 4. restore, then open history again and use the back arrow
                res["opened4"] = open_history(); s.click_xy(*rowxy, settle=2)
                x, y = s._locate("history-restore"); s.click_xy(x, y, settle=4)
                poll(lambda: "file=" in s.pg.url, 20)
                s.pg.goto(s.pg.url.split("&test")[0] + "&test", wait_until="commit")
                poll(lambda: s.snapshot("shell.mode") == "editing" and s.snapshot("targets.save-icon") and (s.snapshot("text") or ""), 60); time.sleep(2)
                kept = s.snapshot("text") or ""; res["restored-nonempty"] = bool(kept)
                s.shot(f"{br}-reloaded")
                res["opened5"] = open_history(); back_to_editing("click", "back-after-restore")
                res["restored-kept"] = (s.snapshot("text") or "").startswith(kept)
                ok = ok1 and ok2 and all(res.values())
                print(f"{'PASS' if ok else 'FAIL'} [{br}] saved={ok1,ok2} {res}", flush=True)
                fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    rowxy = (float(arg("--rowx", 1150)), float(arg("--rowy", 250)))
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/dcr"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docshistback", pyname="docs_history_back_input.py", shots_to=out))
    sys.exit(1 if run(base, testn, rowxy) else 0)
