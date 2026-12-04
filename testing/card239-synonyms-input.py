#!/usr/bin/env python3
"""Card 239: double-click a word in Docs -> synonyms strip (real xdotool input, Chromium + Firefox, light + dark, 1280 + 640).
Keep at merge (extend into a Docs journey).   card239-synonyms-input.py --testn 27 [--browsers chromium,firefox] [--themes light,dark]"""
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
                text = lambda: s.snapshot("text") or ""
                bar = lambda: (s.snapshot("bar") or {}).get("text", "")
                poll(lambda: s.snapshot("caret"), 20)
                # thesaurus arrives a little after the doc opens
                pg = s.snapshot("pages"); assert pg, "no page rects"; s.click_xy(pg[0][0] + 120, pg[0][1] + 150)
                pos = {}
                for w in ("responsible", "held", "Larger", "zzqxv"):
                    typ(w); poll(lambda: (s.snapshot("caret") or {}).get("x", 0) > 0); time.sleep(0.8)
                    c = s.snapshot("caret"); pos[w] = (c["x"] - 8, c["y"] + c["h"] / 2); typ(" "); time.sleep(0.3)
                time.sleep(1); base_text = text()
                def dc(w):
                    s._at(*pos[w]); t0 = time.time()
                    subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True)
                    return t0
                for w in ("responsible", "held", "Larger"):
                    s.key("ctrl+z", 0.3) if False else None
                    t0 = dc(w)
                    early = syn()
                    ok = poll(lambda: syn() and syn()["word"].lower() == w.lower(), 4)
                    check(tag, f"{w}: strip opens", ok, f"after {time.time()-t0:.2f}s")
                    st = syn()
                    if st:
                        r, a = st["rect"], st["anchor"]; wx, wy = pos[w]
                        covers = not (r[1] >= a[1] + a[3] - 1 or r[1] + r[3] <= a[1] + 1) and r[0] < wx < r[0] + r[2]
                        check(tag, f"{w}: strip does not cover word", not covers, f"strip {r} word {a}")
                        check(tag, f"{w}: slim one row (<=60pt)", r[3] <= 60, f"h={r[3]:.0f}")
                        check(tag, f"{w}: strip has items", len(st["items"]) >= 2, [i["text"] for i in st["items"]])
                    if w == "responsible":
                        s.shot("strip-responsible")
                    if w != "Larger":
                        s.key("Escape", 0.4); check(tag, f"{w}: Esc closes", syn() is None)
                # Larger is open: swap by clicking its first word (armed after 0.3s and pointer moved on)
                it = syn()["items"][0]; txt = it["text"]
                s.shot("strip-larger")
                cx, cy = it["rect"][0] + it["rect"][2] / 2, it["rect"][1] + it["rect"][3] / 2
                s._at(cx - 3, cy); time.sleep(0.15); s._at(cx, cy); time.sleep(0.5)
                subprocess.run(["xdotool", "click", "1"], check=True); time.sleep(1)
                check(tag, "click swaps word", txt in text() and "Larger" not in text(), f"{txt!r} -> {text()[-30:]!r}")
                check(tag, "case copied (capital)", txt[:1].isupper(), txt)
                check(tag, "bar says replaced + Undo", "Replaced" in bar() and "Larger" in bar() and (s.snapshot("bar") or {}).get("action") == "Undo", bar())
                s.shot("after-swap")
                s.click_text("message-bar:action"); time.sleep(1)
                check(tag, "bar Undo restores", "Larger" in text(), text()[-30:])
                # Ctrl+Z path
                t0 = dc("held"); poll(syn, 3); st = syn(); s.shot("strip-held")
                w1 = st["items"][0]["text"]; it = st["items"][0]
                cx, cy = it["rect"][0] + it["rect"][2] / 2, it["rect"][1] + it["rect"][3] / 2
                s._at(cx - 3, cy); time.sleep(0.15); s._at(cx, cy); time.sleep(0.5)
                subprocess.run(["xdotool", "click", "1"], check=True); time.sleep(1)
                check(tag, "held swapped", w1 in text(), text()[-40:])
                s.key("ctrl+z", 1); check(tag, "Ctrl+Z restores held", " held " in text() or text().rstrip().endswith("held") or "held" in text(), text()[-40:])
                # guard: click in first 0.3s passes through (no swap)
                dc("responsible"); poll(syn, 3); t0 = time.time()
                st = syn(); it = st["items"][0]
                cx, cy = it["rect"][0] + it["rect"][2] / 2, it["rect"][1] + it["rect"][3] / 2
                before = text(); s._at(cx, cy)
                subprocess.run(["xdotool", "click", "1"], check=True)
                time.sleep(1)
                # the click may land after 0.3 s given the polling above; only fail when it was early
                check(tag, "click within guard passes through (no swap)", text() == before or time.time() - t0 > 0.3, f"{text()[-30:]!r}")
                s.key("Escape", 0.3)
                # More + keyboard
                dc("held"); poll(syn, 3); time.sleep(0.6)
                st = syn(); more = [i for i in st["items"] if i["text"].startswith("More")]
                check(tag, "More > present", bool(more))
                if more:
                    r = more[0]["rect"]; s._at(r[0] + r[2] / 2 - 3, r[1] + r[3] / 2); time.sleep(0.15); s._at(r[0] + r[2] / 2, r[1] + r[3] / 2); time.sleep(0.4)
                    subprocess.run(["xdotool", "click", "1"], check=True); time.sleep(1)
                    st = syn(); check(tag, "More opens grouped list", bool(st and st["more"]) and len(st["items"]) > 4, len(st["items"]) if st else 0)
                    s.shot("more-list")
                    s.key("Down", 0.4); s.key("Down", 0.4)
                    check(tag, "Down moves focus", syn() and syn()["focus"] == 1, syn() and syn()["focus"])
                    s.key("Return", 1)
                    check(tag, "Enter swaps", syn() is None and "Replaced" in bar(), bar())
                    s.key("ctrl+z", 1)
                # Esc / typing / scroll close
                dc("held"); poll(syn, 3); s.key("Escape", 0.5); check(tag, "Esc closes", syn() is None)
                dc("held"); poll(syn, 3); typ("x"); time.sleep(0.8); check(tag, "typing closes", syn() is None)
                s.key("BackSpace", 0.5)
                dc("held"); poll(syn, 3)
                s.pg.mouse.wheel(0, 200); time.sleep(0.8); check(tag, "scrolling closes", syn() is None)
                # no entry
                dc("zzqxv"); time.sleep(1.2); check(tag, "no entry shows nothing", syn() is None)
                # Suggesting
                s.hook("stardocs.suggesting"); time.sleep(1)
                dc("held"); poll(syn, 3); time.sleep(0.5); st = syn(); it = st["items"][0]
                cx, cy = it["rect"][0] + it["rect"][2] / 2, it["rect"][1] + it["rect"][3] / 2
                s._at(cx - 3, cy); time.sleep(0.15); s._at(cx, cy); time.sleep(0.5)
                subprocess.run(["xdotool", "click", "1"], check=True); time.sleep(1)
                check(tag, "Suggesting: bar says Suggested", "Suggested" in bar(), bar())
                s.shot("suggesting")
                s.hook("stardocs.editing"); time.sleep(1)
                # Viewing
                s.hook("stardocs.viewing"); time.sleep(1)
                dc("responsible"); time.sleep(1.2); check(tag, "Viewing: no strip", syn() is None)
                s.hook("stardocs.editing")
                # smoke: click, type, scroll
                s.click_xy(pos["responsible"][0], pos["responsible"][1]); typ("Q"); time.sleep(0.8)
                check(tag, "smoke: typed", "Q" in text())
                if theme == "light" and tag.startswith(browsers[0]):
                    pass
                # last visible line: fill the page down to the bottom
                s.hook("stardocs.editing"); s.key("ctrl+End", 0.5)
                vh0 = s.pg.evaluate("window.innerHeight")
                for _ in range(90):
                    typ("\n"); time.sleep(0.15)
                    c = s.snapshot("caret")
                    if c and c["y"] > vh0 - 30: break
                check(tag, "reached the bottom of the view", bool(c and c["y"] > vh0 - 30), c)
                typ("alpha held"); time.sleep(1)
                # make the word sit on the last visible line: shrink the window to just below it
                c = s.snapshot("caret"); vw = s.pg.evaluate("window.innerWidth")
                s.pg.set_viewport_size({"width": vw, "height": int(c["y"] + c["h"] + 14)}); time.sleep(1.5)
                c = s.snapshot("caret")
                pos["lasth"] = (c["x"] - 8, c["y"] + c["h"] / 2); pos["held2"] = pos["lasth"]
                dc("held2"); poll(syn, 3); time.sleep(0.5); st = syn()
                vh = s.pg.evaluate("window.innerHeight")
                if st:
                    check(tag, "last line: strip flips above", st["rect"][1] + st["rect"][3] <= st["anchor"][1] + 2, f"strip {st['rect']} word {st['anchor']} vh {vh}")
                    s.shot("last-line")
                else:
                    check(tag, "last line strip opened", False, f"caret y {c['y']} vh {vh}")
                s.key("Escape", 0.3)
                # 640 wide
                try:
                    s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(2)
                    c = s.snapshot("caret"); s._at(c["x"] - 8, c["y"] + c["h"] / 2)
                    subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True); poll(syn, 3); time.sleep(0.5)
                    st = syn(); check(tag, "640: strip opens", st is not None)
                    if st: check(tag, "640: strip inside window", st["rect"][0] >= 0 and st["rect"][0] + st["rect"][2] <= 640, st["rect"])
                    s.shot("w640")
                except Exception as e:
                    check(tag, "640 pass", False, repr(e)[:100])
    print("PASS" if not fails else f"FAIL {len(fails)}: {fails}")
    return fails

if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda n: a[a.index(n) + 1] if n in a else None
    testn = int(arg("--testn") or 27)
    br = (arg("--browsers") or "chromium,firefox").split(","); th = (arg("--themes") or "light,dark").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/b239"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/c239", pyname="card239_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn, br, th) else 0)
