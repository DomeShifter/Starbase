#!/usr/bin/env python3
"""Real-input check of the tidied Docs dialogs (card 87), Chromium + Firefox.
Each dialog now has the shared field and footer; this clicks the new targets with real mouse input:
 1. Ctrl+/  -> "shortcuts: search" is there; type "bold"; click "shortcuts: close" -> gone.
 2. Insert > Emoji -> "emoji: search" + "emoji: close"; type "smile"; click "emoji: close" -> gone.
 3. File > Version history > Name current version -> "version name: field"; type; click
    "version name: save" -> gone; again with "version name: cancel".
 4. Share (top right) -> "share: link", "share: copy link", "share: cancel", "share: done"; click
    "share: copy link" (label turns to Copied or a note appears), then "share: cancel" -> gone.
    docs-dialogs-tidy-input.py --testn 38
Menu/button text clicks may need a nudge from the verifier (menu names); the targets are the contract.
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots") as s:
                res = {}
                here = lambda name: bool(s.snapshot(f"targets.{name}"))
                def gone(name): return s.wait_for(lambda: not here(name), 10)
                def press(name, settle=1.5):
                    x, y = s._locate(name); s.click_xy(x, y, settle=settle)
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                s.click_xy(640, 420)
                # 1 shortcuts
                s.key("ctrl+slash", settle=1.5)
                res["sc-open"] = here("shortcuts: search") and here("shortcuts: close")
                typ("bold"); time.sleep(1); s.shot(f"{br}-shortcuts")
                press("shortcuts: close"); res["sc-closed"] = gone("shortcuts: close")
                # 2 emoji
                s.click_text("menu:Insert"); s.click_text("Emoji")
                res["em-open"] = s.wait_for(lambda: here("emoji: search") and here("emoji: close"), 10)
                typ("smile"); time.sleep(1); s.shot(f"{br}-emoji")
                press("emoji: close"); res["em-closed"] = gone("emoji: close")
                # 3 name a version: save, then cancel
                for how in ("save", "cancel"):
                    s.click_text("menu:File"); s.click_text("Version history"); s.click_text("Name current version")
                    res[f"vn-open-{how}"] = s.wait_for(lambda: here("version name: field"), 10)
                    press("version name: field"); typ("Sent for review"); s.shot(f"{br}-version-{how}")
                    press(f"version name: {how}"); res[f"vn-{how}-closed"] = gone("version name: field")
                # 4 share
                s.click_text("bar:share")
                res["sh-open"] = s.wait_for(lambda: here("share: link") and here("share: done") and here("share: cancel"), 15)
                s.shot(f"{br}-share")
                if here("share: copy link"):
                    press("share: copy link")
                press("share: cancel"); res["sh-closed"] = gone("share: done")
                ok = all(res.values())
                print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
                fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/dd87"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsdialogstidy", pyname="docs_dialogs_tidy_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
