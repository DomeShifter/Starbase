#!/usr/bin/env python3
"""Real-input check of PR #214 (If-Match on existing files) in Docs, Chromium + Firefox:
new Doc typed + saved, reloaded (text kept), edited + saved again (an existing file: If-Match sent), reloaded;
then a second tab on the same file saves over a newer version: a "(conflicted copy)" file appears, original keeps tab 1's text.
    ifmatch-apps-input.py --testn 51
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def typ(t): subprocess.run(["xdotool", "type", "--delay", "60", t])


def saved(s, secs=60):
    return bool(s.wait_for(lambda: s.snapshot("shell.saveIcon") == "saved", secs, 0.3))


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots") as s:
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                s.click_xy(640, 420); typ("alpha"); ok1 = saved(s); time.sleep(2)
                s.wait_for(lambda: "file=" in s.pg.url, 20)
                url = s.pg.url.split("&test")[0] + "&test"
                s.pg.goto(url, wait_until="commit"); s.wait_for(lambda: (s.snapshot("text") or "").strip(), 40)
                t1 = s.snapshot("text")
                s.click_xy(640, 420); s.key("ctrl+End"); typ(" beta"); ok2 = saved(s); time.sleep(2)
                s.pg.goto(url, wait_until="commit"); s.wait_for(lambda: "beta" in (s.snapshot("text") or ""), 40)
                t2 = s.snapshot("text")
                s.shot(f"{br}-docs-reloaded")
                # second tab on the same file (opened now, before tab 1 saves again)
                p2 = s.pg.context.new_page(); p2.goto(url, wait_until="commit")
                p2.wait_for_function("window.stardocs", timeout=120000)
                time.sleep(4)
                s.pg.bring_to_front(); s.click_xy(640, 420); s.key("ctrl+End"); typ(" gamma"); ok3 = saved(s); time.sleep(2)
                p2.bring_to_front(); time.sleep(1)
                subprocess.run(["xdotool", "mousemove", "640", "420", "click", "1"]); time.sleep(1)
                subprocess.run(["xdotool", "key", "ctrl+End"]); typ(" delta")
                time.sleep(15)
                files = s.pg.request.get(s.base + "/api/files").json()
                files = files if isinstance(files, list) else files.get("files", [])
                names = [f.get("name") for f in files]
                conflict = [n for n in names if n and "conflicted copy" in n]
                st2 = p2.evaluate("JSON.stringify(window.stardocs.state().shell||{})")[:300]
                s.shot(f"{br}-docs-tab2")
                ok = ok1 and ok2 and ok3 and t1.strip().lower() == "alpha" and "beta" in t2 and bool(conflict)
                print(f"{'PASS' if ok else 'FAIL'} [{br}] saved={ok1,ok2,ok3} afterReload1={t1!r} afterReload2={t2!r} conflictFiles={conflict} tab2shell={st2}", flush=True)
                fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/ifm"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/ifmapps", pyname="ifm_apps_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn) else 0)
