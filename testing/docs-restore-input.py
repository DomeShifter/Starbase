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


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])


BROWSERS = ["chromium", "firefox"]


def run(base, testn, rowxy):
    fails = 0
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots") as s:
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                s.click_xy(640, 420); typ("first")
                ok1 = saved(s); time.sleep(2)
                typ(" second")
                ok2 = saved(s)
                x, y = s._locate("save-icon")
                right = x > 640  # 1280 px window: the icon is in the right-hand group, as in Sheets
                s.click_xy(x, y, settle=3)
                opened = s.snapshot("shell.dialogs.versionHistory") is True
                s.shot(f"{br}-history")
                s.click_xy(*rowxy, settle=2); s.shot(f"{br}-picked")
                shown = s.snapshot("text")
                s.click_xy(1190, 33, settle=4)  # the "Restore this version" pill (no hook target)
                # the app reloads the document after a restore: the hook is briefly gone, so wait for it to come back
                for _ in range(40):
                    try:
                        if s.snapshot("shell.mode"): break
                    except Exception: pass
                    time.sleep(0.5)
                s.shot(f"{br}-after-restore"); print(f"[{br}] url after restore: {s.pg.url}", flush=True)
                closed = s.snapshot("shell.dialogs.versionHistory") is False
                mode = s.snapshot("shell.mode")
                restored = s.snapshot("text")
                s.click_xy(640, 420); typ("X"); time.sleep(1)
                after = s.snapshot("text")
                typed = "X" in (after or "")
                saved(s); s.pg.reload(); reloaded = None
                for _ in range(40):
                    time.sleep(1)
                    try: reloaded = s.snapshot("text")
                    except Exception: continue
                    if reloaded is not None: break
                s.shot(f"{br}-restored")
                ok = ok1 and ok2 and right and opened and closed and mode == "editing" and typed and (restored or "").strip().lower() == "first"
                print(f"{'PASS' if ok else 'FAIL'} [{br}] saved={ok1,ok2} iconRight={right} opened={opened} shownInHistory={shown!r} closed={closed} mode={mode} "
                      f"restoredText={restored!r} typedAfter={typed} afterTyping={after!r} afterReload={reloaded!r}", flush=True)
                fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")  # e.g. the main test server, to reproduce the bug without the fix
    rowxy = (float(arg("--rowx", 1150)), float(arg("--rowy", 250)))
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/dcr"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsrestore", pyname="docs_restore_input.py", shots_to=out))
    sys.exit(1 if run(base, testn, rowxy) else 0)
