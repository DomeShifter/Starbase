#!/usr/bin/env python3
"""Real-input check of Docs spelling (board: spellcheck job C), Chromium + Firefox. NOT RUN when written:
the verify helper runs it and fixes coordinates (WORD_XY = where the first typed word sits on the page).
Steps (each prints one line, PASS only if all hold):
 1. new Doc, type 'colour' Enter 'color' Enter 'teh'; snapshot spell.probe says colour ok / color wrong for
    en-GB (the English dictionaries are downloaded from /spell/<lang>/ on first use, not built in:
    spell.dictionary goes loading -> ready, and nothing is marked before that); spell.defaultLanguage = en-GB.
 2. right-click 'teh': the menu lists 'the'; click it, text becomes 'the'.
 3. type 'wrld', right-click it, 'Add to Dictionary': spell.userWords has 'wrld', spell.sentAdd == 1.
 4. reload: spell.load == ok, spell.userWords still has 'wrld' (kept on the account).
 5. open Sheets as the same account: its word list holds 'wrld' (GET /api/words from the page).
 6. second account ('bob'): spell.userWords does not hold 'wrld'.
 7. US: the shared pref localStorage 'starsheets.spell' (Sheets' Spelling tab) = {"on":true,"lang":"en-US"}:
    probe shows color ok, colour wrong. Off ({"on":false}): spell.proofing false.
    docs-spell-input.py --testn 59
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def word_xy(s, min_x=0, word=None):
    """A point on the word just typed: the hook's caret sits at its end, so go a few points left, mid-line."""
    # the caret sits after the trailing space: the word under the caret is never marked, so it is parked off the word
    poll(lambda: (s.snapshot("caret") or {}).get("x", 0) > min_x and (not word or word in (s.snapshot("spell.misspelled") or [])), 15)  # the caret follows the typing a frame later
    time.sleep(1)
    c = s.snapshot("caret")
    return (c["x"] - 8, c["y"] + c["h"] / 2)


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


def dict_ready(s, secs=30):
    """The load step: Docs downloads the English dictionaries (/spell/<lang>/) when spelling is first on;
    until then nothing is marked. True once both languages are in."""
    return poll(lambda: s.snapshot("spell.dictionary") == "ready" and len(s.snapshot("spell.dictionaryLanguages") or []) == 2, secs)


def probe(s, word, lang):
    for p in s.snapshot("spell.probe") or []:
        if p["word"] == word: return p[lang]
    return None


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        res = {}
        with Session(br, testn=testn, base=base, outdir="shots") as s:
            s.sign_in("ada"); s.open("docs")
            for w in ("wrld", "zorblax"):  # words from an earlier run would hide the underline
                s.pg.evaluate(f"fetch('/api/words/{w}', {{method: 'DELETE'}})")
            # Docs keeps its own copy of the words in browser storage: clear it so an earlier run's word is gone
            s.pg.evaluate("localStorage.clear()")
            time.sleep(1); s.open("docs"); time.sleep(4)
            poll(lambda: s.snapshot("spell.load") == "ok", 30)
            # Before the dictionaries are in, no word may be marked (no false red lines while loading).
            early = (s.snapshot("spell.dictionary"), s.snapshot("spell.misspelled") or [])
            res["no-marks-while-loading"] = early[0] == "ready" or early[1] == []
            res["dict-downloaded"] = dict_ready(s)
            res["gb-colour-ok"] = probe(s, "colour", "gb") is True and probe(s, "color", "gb") is False
            res["gb-organise-aardvark"] = probe(s, "organise", "gb") is True and probe(s, "aardvark", "gb") is True
            res["default-gb"] = s.snapshot("spell.defaultLanguage") == "en-GB"
            s.click_xy(640, 420); typ("teh"); poll(lambda: (s.snapshot("text") or "").endswith("teh")); time.sleep(2)
            xy = word_xy(s, 0, "teh"); s.key("Home"); time.sleep(2)  # the word under the caret is never marked: park the caret
            for _try in range(4):  # the page can lag: retry the right-click until the menu is open
                s.right_click_xy(*xy); time.sleep(1)
                if s.wait_text("context: Ignore All", 3): break
                s.key("Escape"); time.sleep(3)
            s.shot(f"{br}-menu")
            # the menu's suggestions are not hook targets: the first one sits 6 rows (26 points each,
            # up to 6 suggestions) above the "Ignore All" row, which is a target
            res["suggest-the"] = poll(lambda: s.wait_text("context: Ignore All", 5), 6)
            ix, iy = s.snapshot("targets")["context: Ignore All"]
            s.click_xy(ix - 100, iy - 156); res["replaced"] = poll(lambda: (s.snapshot("text") or "").strip() == "the")
            s.click_xy(640, 420); s.key("ctrl+End"); typ(" wrld"); poll(lambda: (s.snapshot("text") or "").endswith("wrld")); time.sleep(2)
            xy = word_xy(s, 372, "wrld"); s.key("Home"); time.sleep(2)
            for _try in range(4):  # the underline can lag the typing: retry the right-click until the entry shows
                s.right_click_xy(*xy); time.sleep(1)
                if s.wait_text("context: Add to Dictionary", 3): break
                s.key("Escape"); time.sleep(3)
            s.shot(f"{br}-menu-add"); s.click_text("context: Add to Dictionary", settle=2)
            res["added"] = poll(lambda: "wrld" in (s.snapshot("spell.userWords") or []))
            res["sent"] = poll(lambda: s.snapshot("spell.sentAdd") == 1)
            s.open("docs"); time.sleep(4); poll(lambda: s.snapshot("spell.load") == "ok", 30)
            res["kept-after-reload"] = "wrld" in (s.snapshot("spell.userWords") or [])
            s.open("sheets"); time.sleep(3)
            words = s.pg.evaluate("fetch('/api/words').then(r=>r.json()).then(j=>j.words)")
            res["in-sheets-list"] = "wrld" in words
            # a word added through the words API (as Sheets does) is on the Docs list after reload
            s.pg.evaluate("fetch('/api/words', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({word: 'zorblax'})})")
            s.open("docs"); time.sleep(4); poll(lambda: s.snapshot("spell.load") == "ok", 30)
            res["sheets-word-in-docs"] = "zorblax" in (s.snapshot("spell.userWords") or [])
            s.pg.evaluate("fetch('/api/words/zorblax', {method: 'DELETE'})")
            s.pg.evaluate("localStorage.setItem('starsheets.spell', JSON.stringify({on: true, lang: 'en-US'}))")
            s.open("docs"); time.sleep(4); poll(lambda: s.snapshot("spell.load") == "ok", 30)
            res["dict-downloaded-after-reload"] = dict_ready(s)
            res["us-color-ok"] = probe(s, "color", "us") is True and probe(s, "colour", "us") is False
            res["us-default"] = s.snapshot("spell.defaultLanguage") == "en-US"
            s.pg.evaluate("localStorage.setItem('starsheets.spell', JSON.stringify({on: false, lang: 'en-GB'}))")
            s.open("docs"); time.sleep(4); poll(lambda: s.snapshot("spell.load") == "ok", 30)
            res["off-no-proofing"] = s.snapshot("spell.proofing") is False
            s.pg.evaluate("localStorage.removeItem('starsheets.spell')")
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
