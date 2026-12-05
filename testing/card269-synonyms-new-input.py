#!/usr/bin/env python3
"""Card 269: double-click words from the 10,001-20,000 range (3 new with synonyms, 1 emptied by the review, 1 old word) in Docs.
   card269-synonyms-input.py --testn 27 [--browsers chromium,firefox]"""
import os, subprocess, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

def poll(cond, secs=10):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.2)
    return False

def typ(t): subprocess.run(["xdotool", "type", "--delay", "60", t])

def run(base, testn, browsers, themes):
    fails = []
    def check(tag, name, ok, info=""):
        print(f"  {'ok  ' if ok else 'FAIL'} {tag} {name} {info}", flush=True)
        if not ok: fails.append(f"{tag} {name}")
    for br in browsers:
        for theme in themes:
            tag = f"{br}/{theme}"
            with Session(br, testn=testn, base=base, theme=theme, outdir=os.path.join("shots", f"{br}-{theme}")) as s:
                print(f"SBK browser: {br} theme {theme}", flush=True)
                s.sign_in("ada"); s.open("docs"); time.sleep(4)
                syn = lambda: s.snapshot("synonyms")
                poll(lambda: s.snapshot("caret"), 20)
                pg = s.snapshot("pages"); assert pg, "no page rects"; s.click_xy(pg[0][0] + 120, pg[0][1] + 150)
                words = ("fabrics", "fleets", "theses", "dinosaurs", "responsible")
                pos = {}
                for w in words:
                    typ(w); poll(lambda: (s.snapshot("caret") or {}).get("x", 0) > 0); time.sleep(0.8)
                    c = s.snapshot("caret"); pos[w] = (c["x"] - 8, c["y"] + c["h"] / 2); typ(" "); time.sleep(0.3)
                time.sleep(2)
                def dc(w):
                    s._at(*pos[w]); subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True)
                for w in words:
                    dc(w)
                    if w == "dinosaurs":
                        time.sleep(1.5); check(tag, "dinosaurs (emptied by review): no synonyms offered", syn() is None)
                        continue
                    ok = poll(lambda: syn() and syn()["word"].lower() == w, 5)
                    check(tag, f"{w}: strip opens", ok)
                    st = syn()
                    if st:
                        check(tag, f"{w}: has >=2 items", len(st["items"]) >= 2, [i["text"] for i in st["items"]])
                        s.shot("strip-" + w)
                    s.key("Escape", 0.4)
    print("PASS" if not fails else f"FAIL {len(fails)}: {fails}")
    return fails

if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda n: a[a.index(n) + 1] if n in a else None
    testn = int(arg("--testn") or 27)
    br = (arg("--browsers") or "chromium,firefox").split(","); th = (arg("--themes") or "light").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/b269"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/c269", pyname="card269_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn, br, th) else 0)
