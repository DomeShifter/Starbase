#!/usr/bin/env python3
"""Card 238 real input: Docs details bar. Chromium + Firefox, light + dark, 1280/960/640 wide.
Checks (hook targets/snapshot, missing data FAILS): bar at the bottom with "Page N of M" + "N words" and a
"Spelling: ..." menu; selection "k of N words"; Tools > Word count Words/Characters; language menu; recount time
(detailsBar.recountMs) on a long document (Chromium only); smoke (click, type, wheel-scroll).
Shots (LOOK) go to --shots. Keep this script: it extends no journey yet (kit has none for Docs).
Run: docs-details-bar-input.py --testn 24 [--browsers chromium,firefox] [--themes light,dark] [--long]"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
THEMES = ["light", "dark"]
TEXT = "The quick brown fox jumps over the lazy dog while seven small birds sing a calm morning song"  # 18 words


def run(base, testn, long_doc):
    fails = 0
    for br in BROWSERS:
        for theme in THEMES:
            res = {}
            try:
                with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                    tag = f"{br}-{theme}"
                    T = lambda: s.snapshot("targets") or {}  # noqa: E731
                    def find(pred, secs=8):
                        return s.wait_for(lambda: next(((k, v) for k, v in T().items() if pred(k)), None), secs)
                    s.pg.on("response", lambda r, tag=tag: print(f"  [{tag}] HTTP {r.status} {r.request.method} {r.url[-70:]}", flush=True) if r.status >= 400 else None)
                    s.pg.on("console", lambda m, tag=tag: print(f"  [{tag}] console.{m.type}: {m.text[:200]}", flush=True) if m.type in ("error", "warning") else None)
                    s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
                    print(f"  [{tag}] save state: {(s.snapshot('shell') or {}).get('saved')}", flush=True)
                    for _ in range(3):
                        s.hook("text.insert", text=TEXT); s.hook("text.newParagraph")
                    time.sleep(1.5)
                    print(f"  [{tag}] save state after typing: {s.snapshot('shell.saved')} / {s.snapshot('shell.saveError')}", flush=True)
                    total = 54
                    for w in (1280, 960, 640):
                        s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
                        a = find(lambda k: k.startswith("details bar: ") and k.endswith("words") and " of " not in k)
                        sp = find(lambda k: k == "details bar: language")
                        pg = find(lambda k: k == "details bar: page")
                        print(f"  [{tag} {w}] words={a} spelling={sp} page={pg}", flush=True)
                        res[f"{w}-words"] = bool(a) and a[0].startswith(f"details bar: {total} word")
                        res[f"{w}-spelling-right"] = bool(a and sp) and sp[1][0] > a[1][0]
                        res[f"{w}-at-bottom"] = bool(a and sp) and a[1][1] > 700 and sp[1][1] > 700 and abs(a[1][1] - sp[1][1]) < 4
                        s.shot(f"{tag}-{w}")
                    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
                    # selection: 11 words from the top
                    s.key("ctrl+Home")
                    for _ in range(11): s.key("ctrl+shift+Right", settle=0.3)
                    sel = find(lambda k: k.startswith("details bar: ") and " of " in k and k.endswith("words"))
                    print(f"  [{tag}] selection target {sel}", flush=True)
                    res["selection"] = bool(sel) and sel[0].startswith("details bar: 11 of 54")
                    s.shot(f"{tag}-selected")
                    # hover note
                    if sel:
                        s.pg.mouse.move(sel[1][0], sel[1][1]); time.sleep(1.8); s.shot(f"{tag}-hover")
                    # language menu
                    sp = find(lambda k: k == "details bar: language")
                    if sp:
                        s.click_text(sp[0]); time.sleep(1)
                        rows = {k: v for k, v in T().items() if k.startswith("details bar language: ")}
                        print(f"  [{tag}] language rows {sorted(rows)[:10]}", flush=True)
                        res["language-menu"] = len(rows) >= 2
                        s.shot(f"{tag}-language")
                        other = next((k for k in rows if "English" not in k), None)
                        if other:
                            s.click_text(other); time.sleep(1.2)
                            lang_now = (s.snapshot("shell.detailsBar") or {}).get("language")
                            res["language-changed"] = bool(lang_now) and lang_now != "en-GB"
                            print(f"  [{tag}] after pick {other!r}: language {lang_now}", flush=True)
                            s.shot(f"{tag}-language-set")
                        else:
                            s.key("Escape")
                    # Word count window
                    s.click_text("menu:Tools"); time.sleep(1)
                    s.click_text("Word count"); time.sleep(1.5)
                    ch = find(lambda k: k == "word count: Characters", 6)
                    res["wordcount-window-choice"] = bool(ch)
                    s.shot(f"{tag}-wordcount")
                    if ch:
                        s.click_text("word count: Characters"); time.sleep(1.5)
                        res["characters-unit"] = (s.snapshot("shell.detailsBar") or {}).get("unit") == "Characters"
                        s.shot(f"{tag}-wordcount-chars")
                        s.click_text("word count: Words"); time.sleep(1)
                    s.key("Escape"); time.sleep(0.5)
                    # smoke: click the page, type, wheel
                    def _py():  # the first page's top edge on screen: moves when the view scrolls
                        pg0 = (s.snapshot("pages") or [None])[0] or {}
                        r0 = pg0.get("rect", pg0) if isinstance(pg0, dict) else pg0
                        return (r0.get("y", r0.get("top")) if isinstance(r0, dict) else r0[1]) if r0 else None
                    pgs = (s.snapshot("pages") or [None])[0]
                    assert pgs, "no pages in the Docs snapshot"
                    r = pgs.get("rect", pgs) if isinstance(pgs, dict) else pgs
                    if isinstance(r, dict): r = [r.get("x", r.get("left")), r.get("y", r.get("top")), r.get("w", r.get("width")), r.get("h", r.get("height"))]
                    s.click_xy(r[0] + min(r[2] / 2, 200), r[1] + 120); time.sleep(0.6)
                    subprocess.run(["xdotool", "type", "--delay", "60", " zzz "]); time.sleep(2)
                    up = find(lambda k: k.startswith("details bar: 55 word"))
                    txt = s.snapshot("text") or ""
                    print(f"  [{tag}] smoke typed: bar={up} zzz-in-text={'zzz' in txt} bars={[k for k in T() if k.startswith('details bar: ')]}", flush=True)
                    res["smoke-click-type"] = bool(up) and "zzz" in txt
                    print(f"  [{tag}] text tail {txt[-60:]!r}", flush=True)
                    for _ in range(45): s.hook("text.newParagraph")  # make the page taller than the view so the wheel has room
                    time.sleep(1.5)
                    y0 = _py()
                    s._at(640, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"]); time.sleep(1.2)
                    y1 = _py()
                    print(f"  [{tag}] wheel scrollY {y0} -> {y1}", flush=True)
                    res["smoke-wheel"] = y0 is not None and y1 is not None and y1 < y0
                    # long document: recount time (Chromium, once)
                    if long_doc and br == "chromium" and theme == "light":
                        chunk = " ".join(["word"] * 256)
                        for i in range(200):
                            s.hook("text.insert", text=chunk); s.hook("text.newParagraph")
                        time.sleep(3)
                        s.hook("text.insert", text="x"); time.sleep(2)
                        db = s.snapshot("shell.detailsBar") or {}
                        print(f"  [{tag}] RECOUNT detailsBar={db} words target={find(lambda k: k.startswith('details bar: ') and k.endswith('words'))}", flush=True)
                        res["recount-measured"] = db.get("recountMs") is not None
                        # the bar must show the same number as Tools > Word count (the engine's own count, also in the window)
                        eng = (s.snapshot("words") or {}).get("words")
                        bar = find(lambda k: k.startswith("details bar: ") and k.endswith("words"))
                        barn = int(bar[0].split(": ")[1].split(" ")[0].replace(",", "")) if bar else None
                        print(f"  [{tag}] bar words {barn} engine words {eng} (54 + zzz + 200x256 + x = {54 + 1 + 51200 + 1})", flush=True)
                        res["bar-equals-engine"] = barn is not None and barn == eng == 54 + 1 + 51200 + 1
                        s.click_text("menu:Tools"); time.sleep(1); s.click_text("Word count"); time.sleep(2)
                        s.shot(f"{tag}-wordcount-long")
                        s.key("Escape"); time.sleep(0.5)
            except Exception as e:
                res["error"] = False; print(f"  [{br}-{theme}] {type(e).__name__}: {str(e)[:300]}", flush=True)
            ok = bool(res) and all(res.values())
            print(f"{'PASS' if ok else 'FAIL'} [{br}-{theme}] {res}", flush=True)
            fails += not ok
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d  # noqa: E731
    testn = int(arg("--testn", 0)) or None
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if arg("--themes"): THEMES[:] = arg("--themes").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/b238"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsdetailsbar", pyname="docs_details_bar_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn, "--long" in a) else 0)
