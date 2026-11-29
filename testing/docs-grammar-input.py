#!/usr/bin/env python3
"""Real-input check of Docs grammar checking (board card 56), Chromium + Firefox. NOT RUN when written:
the verify helper runs it. Reads the hook snapshot's `grammar` entry (stardocs/app/src/grammar.rs):
{on, dialect, state: idle|loading|ready|failed, sent, answered, findings, waiting, error}.
Counts are compared with a baseline read first, never with absolute numbers.
Steps (each prints one line, PASS only if all hold):
 1. the three shared files are served: /spell/grammar/worker.js, grammar.js, grammar_bg.wasm (HEAD 200).
 2. new empty Doc: grammar.on true, dialect en-GB, state idle (the checker is NOT fetched before it is needed).
 3. type 'I could of': state becomes ready (loaded on first use), answered and findings go up by >= 1,
    and the typed text arrived whole while the checker was still loading (typing never waits).
 4. right-click the marked words: the menu lists the target 'context: Suggestion: could have' (blue double
    underline = grammar; screenshot <browser>-grammar-menu.png); click it: the text becomes 'I could have'.
 5. correct British text on a new line ('She learnt to drive and he spilt the tea.'): answered goes up,
    findings does not (PronounVerbAgreement / CompoundNouns are off).
 6. a misspelt word ('wrld') stays a SPELLING mark: spell.misspelled has it, grammar findings unchanged.
 7. US: localStorage starsheets.spell = {"on":true,"lang":"en-US"}, reload: grammar.dialect en-US.
 8. grammar off: {"on":true,"lang":"en-GB","grammar":false}, reload, type 'I could of': grammar.on false,
    state stays idle, findings 0. Spelling off ({"on":false}) also turns grammar off.
    docs-grammar-input.py --testn 56
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
FILES = ["worker.js", "grammar.js", "grammar_bg.wasm"]
FIX = "context: Suggestion: could have"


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


def g(s, key):
    return (s.snapshot("grammar") or {}).get(key)


def text(s):
    return (s.snapshot("text") or "").strip()


def set_pref(s, pref):
    if pref is None: s.pg.evaluate("localStorage.removeItem('starsheets.spell')")
    else: s.pg.evaluate(f"localStorage.setItem('starsheets.spell', JSON.stringify({json.dumps(pref)}))")
    s.open("docs"); time.sleep(4)
    poll(lambda: s.snapshot("spell.load") == "ok", 30)


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        res = {}
        with Session(br, testn=testn, base=base, outdir="shots") as s:
            s.sign_in("ada"); s.open("docs")
            s.pg.evaluate("localStorage.clear()")
            time.sleep(1); s.open("docs"); time.sleep(4)
            poll(lambda: s.snapshot("spell.load") == "ok", 30)
            codes = [s.pg.evaluate(f"fetch('/spell/grammar/{f}', {{method: 'HEAD'}}).then(r => r.status)") for f in FILES]
            res["files-served"] = codes == [200, 200, 200]
            res["on-british-idle"] = (g(s, "on"), g(s, "dialect"), g(s, "state")) == (True, "en-GB", "idle")
            base_answered, base_found = g(s, "answered") or 0, g(s, "findings") or 0
            s.click_xy(640, 420); typ("I could of")
            res["typing-not-held-up"] = poll(lambda: text(s) == "I could of", 10)
            res["loaded-on-first-use"] = poll(lambda: g(s, "state") == "ready", 60)
            res["found"] = poll(lambda: (g(s, "answered") or 0) > base_answered and (g(s, "findings") or 0) > base_found, 30)
            print(f"{br} counts: answered {base_answered}->{g(s, 'answered')}, findings {base_found}->{g(s, 'findings')}, error {g(s, 'error')}")
            time.sleep(1); c = s.snapshot("caret"); xy = (c["x"] - 8, c["y"] + c["h"] / 2)  # on 'of', the last word typed
            for _try in range(4):  # the page can lag: retry the right-click until the suggestion shows
                s.right_click_xy(*xy); time.sleep(1)
                if s.wait_text(FIX, 3): break
                s.key("Escape"); time.sleep(3)
            s.shot(f"{br}-grammar-menu")
            res["menu-suggests-could-have"] = bool(s.wait_text(FIX, 5))
            if res["menu-suggests-could-have"]: s.click_text(FIX, settle=2)
            res["fixed"] = poll(lambda: text(s) == "I could have", 10)
            # correct British text: checked, nothing found
            a0, f0 = g(s, "answered") or 0, g(s, "findings") or 0
            s.click_xy(640, 420); s.key("ctrl+End"); s.key("Return"); typ("She learnt to drive and he spilt the tea.")
            poll(lambda: text(s).endswith("spilt the tea."), 15)
            res["british-checked"] = poll(lambda: (g(s, "answered") or 0) > a0 and (g(s, "waiting") or 0) == 0, 30)
            time.sleep(3)
            res["british-clean"] = (g(s, "findings") or 0) == f0
            # a misspelt word is spelling's, not grammar's
            f1 = g(s, "findings") or 0
            s.key("Return"); typ("The wrld is big. "); poll(lambda: "wrld" in (s.snapshot("spell.misspelled") or []), 15); time.sleep(4)
            res["spelling-stays-spelling"] = "wrld" in (s.snapshot("spell.misspelled") or []) and (g(s, "findings") or 0) == f1
            s.shot(f"{br}-grammar-and-spelling")
            set_pref(s, {"on": True, "lang": "en-US"})
            res["us-dialect"] = (g(s, "on"), g(s, "dialect")) == (True, "en-US")
            set_pref(s, {"on": True, "lang": "en-GB", "grammar": False})
            s.click_xy(640, 420); s.key("ctrl+End"); s.key("Return"); typ("I could of"); poll(lambda: text(s).endswith("I could of"), 10); time.sleep(5)
            res["switch-off"] = (g(s, "on"), g(s, "state"), g(s, "findings") or 0) == (False, "idle", 0)
            set_pref(s, {"on": False, "lang": "en-GB"})
            res["off-with-spelling"] = g(s, "on") is False
            set_pref(s, None)
        for k, v in res.items():
            print(f"{br} {k}: {'PASS' if v else 'FAIL'}")
        fails += sum(1 for v in res.values() if not v)
    print("PASS" if not fails else f"FAIL ({fails})")
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda n: a[a.index(n) + 1] if n in a else None
    testn = int(arg("--testn") or 56); base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/grm"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsgrammar", pyname="docs_grammar_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
