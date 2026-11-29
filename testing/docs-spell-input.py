#!/usr/bin/env python3
"""Real-input check of Docs spelling (board: spellcheck job C), Chromium + Firefox. NOT RUN when written:
the verify helper runs it and fixes coordinates (WORD_XY = where the first typed word sits on the page).
Steps (each prints one line, PASS only if all hold):
 1. new Doc, type 'colour' Enter 'color' Enter 'teh'; snapshot spell.probe says colour ok / color wrong for
    en-GB (full English dictionary in the build, not the small fallback list); spell.defaultLanguage = en-GB.
 2. right-click 'teh': the menu lists 'the'; click it, text becomes 'the'.
 3. type 'wrld', right-click it, 'Add to Dictionary': spell.userWords has 'wrld', spell.sentAdd == 1.
 4. reload: spell.load == ok, spell.userWords still has 'wrld' (kept on the account).
 5. open Sheets as the same account: its word list holds 'wrld' (GET /api/words from the page).
 6. second account ('bob'): spell.userWords does not hold 'wrld'.
 7. US: localStorage starbase_spell_language = en-US, new Doc: probe shows color ok, colour wrong.
    docs-spell-input.py --testn 59
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
WORD_XY = (330, 300)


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


def probe(s, word, lang):
    for p in s.snapshot("spell.probe") or []:
        if p["word"] == word: return p[lang]
    return None


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        res = {}
        with Session(br, testn=testn, base=base, outdir="shots") as s:
            s.sign_in("ada"); s.open("docs"); time.sleep(4)
            poll(lambda: s.snapshot("spell.load") == "ok", 30)
            res["gb-colour-ok"] = probe(s, "colour", "gb") is True and probe(s, "color", "gb") is False
            res["gb-organise-aardvark"] = probe(s, "organise", "gb") is True and probe(s, "aardvark", "gb") is True
            res["default-gb"] = s.snapshot("spell.defaultLanguage") == "en-GB"
            s.click_xy(640, 420); typ("teh"); time.sleep(2)
            s.right_click_xy(*WORD_XY); time.sleep(1); s.shot(f"{br}-menu")
            res["suggest-the"] = poll(lambda: s.wait_text("the", 5) is not None, 6)
            s.click_text("the"); res["replaced"] = poll(lambda: (s.snapshot("text") or "").strip() == "the")
            s.key("ctrl+a"); typ("wrld"); time.sleep(2)
            s.right_click_xy(*WORD_XY); s.click_text("Add to Dictionary", settle=2)
            res["added"] = poll(lambda: "wrld" in (s.snapshot("spell.userWords") or []))
            res["sent"] = poll(lambda: s.snapshot("spell.sentAdd") == 1)
            s.pg.reload(); time.sleep(4); poll(lambda: s.snapshot("spell.load") == "ok", 30)
            res["kept-after-reload"] = "wrld" in (s.snapshot("spell.userWords") or [])
            s.open("sheets"); time.sleep(3)
            words = s.pg.evaluate("fetch('/api/words').then(r=>r.json()).then(j=>j.words)")
            res["in-sheets-list"] = "wrld" in words
            s.pg.evaluate("localStorage.setItem('starbase_spell_language','en-US')")
            s.open("docs"); time.sleep(4); poll(lambda: s.snapshot("spell.load") == "ok", 30)
            res["us-color-ok"] = probe(s, "color", "us") is True and probe(s, "colour", "us") is False
            res["us-default"] = s.snapshot("spell.defaultLanguage") == "en-US"
        with Session(br, testn=testn, base=base, outdir="shots") as s2:
            s2.sign_in("bob"); s2.open("docs"); time.sleep(4); poll(lambda: s2.snapshot("spell.load") == "ok", 30)
            res["second-account-separate"] = "wrld" not in (s2.snapshot("spell.userWords") or [])
        for k, v in res.items():
            print(f"{br} {k}: {'PASS' if v else 'FAIL'}")
        fails += sum(1 for v in res.values() if not v)
    print("PASS" if not fails else f"FAIL ({fails})")
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda n: a[a.index(n) + 1] if n in a else None
    testn = int(arg("--testn") or 59); base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/spc"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsspell", pyname="docs_spell_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
