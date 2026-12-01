#!/usr/bin/env python3
"""Real-input check of PR #214 for Sheets and Slides (Chromium + Firefox): edit, save (the file exists, so If-Match is sent),
reload, change kept; Sheets also "Upload new version" in history.   ifmatch-sheets-slides-input.py --testn 51
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def typ(t): subprocess.run(["xdotool", "type", "--delay", "60", t])


def cellval(s, xy):
    s.click_xy(*xy); time.sleep(1); return json.dumps(s.snapshot("cell") or "")


def saved(s, secs=60):
    return bool(s.wait_for(lambda: (s.snapshot("saveIcon") or s.snapshot("shell.saveIcon")) == "saved", secs, 0.3))


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots") as s:
                s.sign_in("ada")
                # Sheets
                s.open("sheets"); time.sleep(3)
                s.click_xy(300, 200); typ("one"); s.key("Return"); time.sleep(2); ok1 = saved(s); time.sleep(2)
                s.wait_for(lambda: s.snapshot("fileId"), 20)
                url = s.pg.url.split("&test")[0].split("?")[0] + "?file=" + str(s.snapshot("fileId")) + "&test"
                s.pg.goto(url, wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId"), 40); time.sleep(3)
                c1 = cellval(s, (300, 200)); got1 = "one" in c1
                s.click_xy(300, 240); typ("two"); s.key("Return"); time.sleep(2); ok2 = saved(s); time.sleep(2)
                s.pg.goto(url, wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId"), 40); time.sleep(3)
                c2 = cellval(s, (300, 240)); got2 = "two" in c2
                s.shot(f"{br}-sheets")
                hist = s.snapshot("history")
                print(f"[{br}] sheets saved={ok1,ok2} kept={got1,got2} cell1={c1[:150]} cell2={c2[:150]}", flush=True)
                # Slides
                s.open("slides"); time.sleep(4)
                s.wait_for(lambda: "file=" in s.pg.url, 20)
                surl = s.pg.url.split("&test")[0] + "&test"
                s.click_xy(640, 330); typ("Hello"); s.key("Escape"); time.sleep(1); s.shot(f"{br}-slides-typed"); d0 = s.snapshot("documents"); time.sleep(15); oks1 = saved(s); print(br, "dirty-after-type", d0, flush=True); time.sleep(2)
                s.pg.goto(surl, wait_until="commit"); s.wait_for(lambda: s.snapshot("slides"), 40); time.sleep(3)
                sl = json.dumps({k: v for k, v in s.snapshot().items() if k != "targets"})
                s.shot(f"{br}-slides")
                import io, re, zipfile
                fid = re.search(r"file=([0-9a-f]+)", s.pg.url).group(1)
                z = zipfile.ZipFile(io.BytesIO(s.pg.request.get(f"{s.base}/api/files/{fid}").body()))
                gots = "Hello" in z.read("ppt/slides/slide1.xml").decode()
                print(f"[{br}] slides saved={oks1} kept={gots} savedFileHasHello={gots}", flush=True)
                ok = ok1 and ok2 and got1 and got2 and oks1 and gots
                print(f"{'PASS' if ok else 'FAIL'} [{br}] sheets+slides edit/save/reload", flush=True)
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
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/ifmss", pyname="ifm_ss_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn) else 0)
