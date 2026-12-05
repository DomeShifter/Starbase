#!/usr/bin/env python3
"""Real-input check of Docs' Version history on the shared version client (card 163 slice 2), Chromium + Firefox, light, 1280 and 640.
Ada: new Doc, three typed edits each saved; one version named by the real server call; clock icon (target save-icon) opens the
panel: versions with times and authors, the name shows; open an older one (read-only), Restore -> "Restored ... Undo" -> Undo
-> text back; 105 restores by API, reopen, wheel the panel until Load more shows (history:load-more), click it, more rows.
Smoke (card 109): click into the page, type, wheel-scroll, each asserted. Keep this script (extends docs-history-verify-input.py).
Run (no --remote):  docs-history-client-input.py --testn 23 [--shots DIR] [--widths 1280,640]
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U  # noqa: E402

if "--remote" not in sys.argv:
    a = sys.argv[1:]
    sys.exit(U.ship_and_run(os.path.abspath(__file__), a, "/tmp/dhc-in", pyname="p.py", shots_to=(a[a.index("--shots") + 1] if "--shots" in a else None)))

BROWSERS = os.environ.get("HB", "chromium,firefox").split(",")
WIDTHS = [int(x) for x in (sys.argv[sys.argv.index("--widths") + 1] if "--widths" in sys.argv else "1280,640").split(",")]
TESTN = int(sys.argv[sys.argv.index("--testn") + 1])
fails = 0


def check(name, ok, extra=""):
    global fails
    fails += not ok
    print(f"{'PASS' if ok else 'FAIL'} {name} {extra if not ok else ''}", flush=True)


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
    for i, part in enumerate(txt.split("\n")):
        if i:
            subprocess.run(["xdotool", "key", "Return"])
        if part:
            subprocess.run(["xdotool", "type", "--delay", "30", part])


for br in BROWSERS:
    for w in WIDTHS:
        t = f"{br}@{w}"
        with U.Session(br, testn=TESTN, outdir=os.environ.get("SHOTS", "shots"), theme="light") as s:
            v = lambda k: (s.snapshot("shell.versions") or {}).get(k)
            panel = lambda k: (v("panel") or {}).get(k)
            tg = lambda: s.snapshot("targets") or {}
            saved = lambda: poll(lambda: s.snapshot("shell.saveIcon") == "saved", 60)
            icon = lambda: s.click_xy(*s._locate("save-icon"), settle=3)
            s.sign_in("ada")
            s.pg.set_viewport_size({"width": w, "height": 800})
            s.open("docs")
            time.sleep(3)
            s.click_xy(w // 2, 420)
            for word in ("first", " second", " third"):
                typ(word)
                check(f"{t} saved after '{word.strip()}'", saved())
                time.sleep(2)
            fid = s.pg.url.split("file=")[1].split("&")[0]
            api = s.ctx.request
            vs = api.get(s.base + f"/api/files/{fid}/history").json()["versions"]
            check(f"{t} server kept earlier versions", len(vs) >= 2, len(vs))
            name = s.unique("Named")
            r = api.post(s.base + f"/api/files/{fid}/versions/{vs[0]['v']}/name?name={name}")
            check(f"{t} name call answers 200", r.status == 200, r.status)
            full = str(s.snapshot("text") or "")
            icon()
            check(f"{t} panel opens with versions", poll(lambda: panel("open") is True and (v("listed") or 0) >= 3))
            rows = str(v("rows") or "")
            check(f"{t} named version shows its name", name in rows)
            check(f"{t} authors shown (ada)", "ada" in rows)
            s.shot(f"list-{br}-{w}")
            s.click_text("history:row-1")
            check(f"{t} older version opens read-only", poll(lambda: v("selected") not in (None, "current")) and poll(lambda: s.snapshot("shell.mode") == "viewing"))
            s.shot(f"older-{br}-{w}")
            s.click_text("history:restore")
            check(f"{t} restore closes + Undo toast", poll(lambda: panel("toast") is not None and panel("open") is False, 30))
            s.click_text("history:undo")
            check(f"{t} undo removes toast", poll(lambda: panel("toast") is None, 30))
            check(f"{t} undo brings the text back", poll(lambda: str(s.snapshot("text") or "") == full, 20))
            if w >= 1000:
                for _ in range(105):  # 105 real restores = more than one page
                    vv = api.get(s.base + f"/api/files/{fid}/history").json()["versions"]
                    if api.post(s.base + f"/api/files/{fid}/versions/{vv[-1]['v']}/restore").status != 200:
                        break
                s.open("docs", path=f"/docs/?file={fid}&test")
                time.sleep(4)
                icon()
                poll(lambda: (v("listed") or 0) > 3, 30)
                n0 = v("listed") or 0
                y = None
                for _ in range(80):
                    s.pg.mouse.move(w - 150, 400)
                    y = tg().get("history:load-more")
                    if y and 0 < y[1] < 780:
                        break
                    s.pg.mouse.wheel(0, 1500)
                    time.sleep(0.5)
                check(f"{t} Load more reached by wheel ({n0} rows)", bool(y) and 0 < y[1] < 780)
                s.click_text("history:load-more", settle=3)
                check(f"{t} Load more adds older versions", poll(lambda: (v("listed") or 0) > n0, 30))
                s.shot(f"loadmore-{br}-{w}")
                s.key("Escape", settle=2)
            else:
                s.key("Escape", settle=2)
            check(f"{t} panel closed", poll(lambda: panel("open") is False))
            # smoke: click into the page, type, wheel-scroll
            s.click_xy(w // 2, 420, settle=1)
            before = str(s.snapshot("text") or "")
            typ("smk")
            check(f"{t} smoke typing", poll(lambda: str(s.snapshot("text") or "") != before, 8))
            typ("\n".join(f"line{i}" for i in range(60)))
            time.sleep(2)
            clip = {"x": 100, "y": 150, "width": 500, "height": 500}
            a = s.pg.screenshot(clip=clip)
            s._at(w // 2, 420)
            s.shot(f"smoke-before-{br}-{w}")
            for _ in range(8):
                subprocess.run(["xdotool", "click", "4"])
                time.sleep(0.2)
            time.sleep(1.5)
            s.shot(f"smoke-after-{br}-{w}")
            check(f"{t} smoke wheel scroll", s.pg.screenshot(clip=clip) != a)
print("ALL PASS" if fails == 0 else f"{fails} FAIL")
sys.exit(1 if fails else 0)
