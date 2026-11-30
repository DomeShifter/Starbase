#!/usr/bin/env python3
"""Verify run for Docs version history (card 151 PR #378), Chromium + Firefox, light, 1280 and 640 wide.
Ada: new Doc, two saves; clock icon (target save-icon) opens the shared panel (no Back arrow); row 2 = read-only strip;
Restore closes the panel + Undo toast; Undo works; Esc and the panel X close. Bob (doc shared view): list, no Restore.
Smoke (card 109): click into the page, type, wheel-scroll, each must take effect (also after the panel closed).
Run:  docs-history-verify-input.py --testn 48 [--shots DIR]
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U  # noqa: E402
if "--remote" not in sys.argv:
    a = sys.argv[1:]
    sys.exit(U.ship_and_run(os.path.abspath(__file__), a, "/tmp/dhv-in", pyname="p.py", shots_to=(a[a.index("--shots") + 1] if "--shots" in a else None)))

BROWSERS = (sys.argv[sys.argv.index("--browsers") + 1] if "--browsers" in sys.argv else "chromium,firefox").split(",")
fails = 0


def check(name, ok, extra=""):
    global fails
    fails += not ok
    print(f"{'PASS' if ok else 'FAIL'} {name} {extra if not ok else ''}", flush=True)


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def typ(txt): subprocess.run(["xdotool", "type", "--delay", "60", txt])


def smoke(s, tag):
    s.click_xy(640 if s.pg.viewport_size["width"] > 700 else 300, 420, settle=1)
    before = str(s.snapshot("text") or "")
    typ("smk")
    check(f"{tag} smoke typing", poll(lambda: str(s.snapshot("text") or "") != before, 8))
    typ("\n".join(f"line{i}" for i in range(60)))
    time.sleep(2)
    clip = {"x": 100, "y": 150, "width": 500, "height": 500}
    a = s.pg.screenshot(clip=clip)
    s._at(300, 420)
    for _ in range(6): subprocess.run(["xdotool", "click", "5"]); time.sleep(0.2)
    time.sleep(1.5)
    check(f"{tag} smoke wheel scroll", s.pg.screenshot(clip=clip) != a)


for br in BROWSERS:
    testn = int(sys.argv[sys.argv.index("--testn") + 1])
    with U.Session(br, testn=testn, outdir="shots") as s:
        h = lambda k: (s.snapshot("shell.history") or {}).get(k)
        tg = lambda: s.snapshot("targets") or {}
        saved = lambda: poll(lambda: s.snapshot("shell.saveIcon") == "saved", 60)
        icon = lambda: s.click_xy(*s._locate("save-icon"), settle=3)
        s.sign_in("ada"); s.open("docs"); time.sleep(3)
        s.click_xy(640, 420); typ("first"); saved(); time.sleep(2)
        typ(" second"); saved()
        url = s.pg.url
        for w in (1280, 640):
            t = f"{br}@{w}"
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)
            icon()
            check(f"{t} clock opens panel", poll(lambda: h("open") is True))
            check(f"{t} no Back arrow", "history-back" not in tg())
            check(f"{t} rows>=2", poll(lambda: "history:row-1" in tg()))
            s.shot(f"{br}-{w}-list")
            full = str(s.snapshot("text") or "")
            s.click_text("history:row-1")
            check(f"{t} row 2 = read-only strip", poll(lambda: h("selected") == 1) and "history:show-changes" in tg() and True)
            if w == 1280:
                for i in range(4): print("DBG mode", s.snapshot("shell.mode"), flush=True); time.sleep(2)
                s._at(500, 500); time.sleep(0.5); s._at(520, 520); time.sleep(1)
                print("DBG mode after mouse move", s.snapshot("shell.mode"), flush=True)
                check(f"{t} older version shown in Viewing", s.snapshot("shell.mode") == "viewing")
                s.click_xy(500, 400, settle=1); before = str(s.snapshot("text") or ""); typ("zzz"); time.sleep(1.5)
                print("DBG ro", repr(before), repr(str(s.snapshot("text") or "")), flush=True); s.shot(f"{br}-ro")
                check(f"{t} row 2 read-only: typing does not change text", str(s.snapshot("text") or "") == before and "zzz" not in str(s.snapshot("text") or ""))
            s.shot(f"{br}-{w}-older")
            if w == 1280:
                s.click_text("history:restore")
                poll(lambda: h("toast") is not None, 30); txt_restored = str(s.snapshot("text") or "")
                check(f"{t} restore closes + toast", poll(lambda: h("toast") is not None and h("open") is False, 30))
                s.shot(f"{br}-{w}-toast")
                print("DBG undo target", tg().get("history:undo"), flush=True)
                s.click_text("history:undo")
                print("DBG after-restore text", repr(txt_restored), flush=True)
                for i in range(6):
                    s._at(600 + i * 20, 300); time.sleep(1.5)
                s.shot(f"{br}-afterundo"); print("DBG after-undo", h("toast"), repr(str(s.snapshot("text") or "")), repr(full), flush=True)
                check(f"{t} undo removes toast", poll(lambda: h("toast") is None, 30))
                check(f"{t} undo brings text back", poll(lambda: str(s.snapshot("text") or "") == full, 15))
                check(f"{t} editing after undo", poll(lambda: s.snapshot("shell.mode") == "editing"))
                icon(); s.key("Escape", settle=2)
                check(f"{t} esc closes", poll(lambda: h("open") is False))
                icon(); s.click_text("history:close")
                check(f"{t} x closes", poll(lambda: h("open") is False and s.snapshot("shell.mode") == "editing"))
                smoke(s, t)
            else:
                s.key("Escape", settle=2)
                check(f"{t} esc closes", poll(lambda: h("open") is False))
        # share with bob (view) by API, then bob
        fid = s.pg.url.split("file=")[1].split("&")[0]
        r = s.ctx.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": "view"}}), headers={"content-type": "application/json"})
        check(f"{br} share to bob", r.status == 200, r.status)
    with U.Session(br, testn=testn, outdir="shots") as s:
        h = lambda k: (s.snapshot("shell.history") or {}).get(k)
        tg = lambda: s.snapshot("targets") or {}
        s.sign_in("bob"); s.open("docs", path=f"/docs/?file={fid}&test"); time.sleep(4)
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2)
        poll(lambda: "save-icon" in tg(), 30)
        s.click_xy(*s._locate("save-icon"), settle=3)
        check(f"{br} bob panel opens", poll(lambda: h("open") is True))
        check(f"{br} bob list shows", poll(lambda: "history:row-0" in tg() or "history:row-1" in tg()))
        s.click_text("history:row-1") if "history:row-1" in tg() else None
        time.sleep(1)
        check(f"{br} bob no Restore", "history:restore" not in tg(), h("can_restore"))
        s.shot(f"{br}-bob")
print("ALL PASS" if fails == 0 else f"{fails} FAIL")
sys.exit(1 if fails else 0)
