#!/usr/bin/env python3
"""Real-input check of Docs grammar checking (board card 56), Chromium + Firefox. Reads the hook snapshot's `grammar` entry (stardocs/app/src/grammar.rs):
{on, dialect, state: idle|loading|ready|failed, sent, answered, findings, waiting, error}.
Counts are compared with a baseline read first, never with absolute numbers.
Steps (each prints one line, PASS only if all hold):
 1. the three shared files are served: /spell/grammar/worker.js, grammar.js, grammar_bg.wasm (HEAD 200).
 2. new empty Doc: grammar.on true, dialect en-GB, state idle (the checker is NOT fetched before it is needed).
 3. type 'I could of': state becomes ready (loaded on first use), answered and findings go up by >= 1,
    and the typed text arrived whole while the checker was still loading (typing never waits).
 4. right-click the marked words: the menu lists the target 'context: Suggestion: could have' (blue double
    underline = grammar; screenshot <browser>-grammar-menu.png); click it: the text becomes 'I could have'.
 5. a table of wrong sentences (WRONG: each marked) and right British ones (RIGHT: each answered clean), read
    from grammar.recent (the newest answer per paragraph); the counts are cumulative, so they cannot show "clean".
    Also: frame gaps (requestAnimationFrame) while typing 174 keys during the checker's load, against the same
    typing with grammar off; and the checker's Worker is constructed exactly once.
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


def marks(s, para):
    """Rules found in the NEWEST answer for exactly this paragraph (None = not answered yet)."""
    for r in reversed(g(s, "recent") or []):
        if r["text"].strip() == para.strip(): return [m["rule"] for m in r["marks"]]
    return None


WRONG = ["I ate a apple.", "Their is a problem.", "He could of won."]  # every one must be marked
RIGHT = ["She learnt to drive and he spilt the tea.", "I ate an apple.", "There is a problem.", "He could have won.",
         "The colour of the harbour was grey."]  # none may be marked (British)
GAPS = """(() => { window.__gaps = []; let last = performance.now(); const f = t => { const n = performance.now();
  window.__gaps.push(n - last); last = n; window.__gapraf = requestAnimationFrame(f); }; requestAnimationFrame(f); })()"""
COUNT_WORKERS = """(() => { if (window.__W) return; window.__W = window.Worker; window.__workers = 0;
  window.Worker = function (...a) { window.__workers++; return new window.__W(...a); }; })()"""


def gaps(s):
    v = s.pg.evaluate("(() => { cancelAnimationFrame(window.__gapraf); return window.__gaps.slice(5); })()")
    return {"frames": len(v), "max_ms": round(max(v or [0])), "over_50ms": sum(1 for x in v if x > 50), "over_100ms": sum(1 for x in v if x > 100)}


LONG = "The quick brown fox jumps over the lazy dog while the checker loads in the background. "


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
            s.pg.evaluate(COUNT_WORKERS); s.pg.evaluate(GAPS)
            s.click_xy(640, 420); typ(LONG); typ(LONG)  # the checker is fetched and started DURING this typing
            res["typing-smooth-while-loading"] = poll(lambda: text(s) == (LONG + LONG).strip(), 20)
            on = gaps(s); print(f"{br} frame gaps while typing 174 keys, grammar loading+checking: {on}")
            s.key("Return"); typ("I could of")
            res["typing-not-held-up"] = poll(lambda: text(s).endswith("I could of"), 10)
            res["loaded-on-first-use"] = poll(lambda: g(s, "state") == "ready", 60)
            res["found"] = poll(lambda: "ModalOf" in (marks(s, "I could of") or []), 30) and (g(s, "answered") or 0) > base_answered
            res["long-text-clean"] = marks(s, LONG + LONG) == []
            print(f"{br} counts: answered {base_answered}->{g(s, 'answered')}, findings {base_found}->{g(s, 'findings')}, error {g(s, 'error')}")
            time.sleep(1); c = s.snapshot("caret"); xy = (c["x"] - 8, c["y"] + c["h"] / 2)  # on 'of', the last word typed
            for _try in range(4):  # the page can lag: retry the right-click until the suggestion shows
                s.right_click_xy(*xy); time.sleep(1)
                if s.wait_text(FIX, 3): break
                s.key("Escape"); time.sleep(3)
            s.shot(f"{br}-grammar-menu")
            res["menu-suggests-could-have"] = bool(s.wait_text(FIX, 5))
            if res["menu-suggests-could-have"]: s.click_text(FIX, settle=2)
            res["fixed"] = poll(lambda: text(s).endswith("I could have"), 10)
            # one table over every example: wrong ones marked, right ones (British) clean
            for i, para in enumerate(WRONG + RIGHT):
                s.click_xy(640, 420); s.key("ctrl+End"); s.key("Return"); typ(para)
                poll(lambda: marks(s, para) is not None and (g(s, "waiting") or 0) == 0, 30); time.sleep(1)
                m = marks(s, para); print(f"{br} {para!r}: {m}")
                res[f"{'marked' if i < len(WRONG) else 'clean'}: {para}"] = bool(m) if i < len(WRONG) else m == []
            # a misspelt word is spelling's, not grammar's
            s.key("Return"); typ("The wrld is big."); poll(lambda: "wrld" in (s.snapshot("spell.misspelled") or []), 15)
            poll(lambda: marks(s, "The wrld is big.") is not None, 20)
            res["spelling-stays-spelling"] = "wrld" in (s.snapshot("spell.misspelled") or []) and marks(s, "The wrld is big.") == []
            res["checker-started-once"] = s.pg.evaluate("window.__workers") == 1 and g(s, "state") == "ready"
            s.shot(f"{br}-grammar-and-spelling")
            set_pref(s, {"on": True, "lang": "en-US"})
            res["us-dialect"] = (g(s, "on"), g(s, "dialect")) == (True, "en-US")
            set_pref(s, {"on": True, "lang": "en-GB", "grammar": False})
            s.pg.evaluate(GAPS)
            s.click_xy(640, 420); s.key("ctrl+End"); s.key("Return"); typ(LONG); typ(LONG); poll(lambda: text(s).endswith((LONG + LONG).strip()), 20)
            off = gaps(s); print(f"{br} frame gaps while typing 174 keys, grammar OFF: {off}")
            res["no-stall-vs-grammar-off"] = on["max_ms"] <= max(100, 2 * off["max_ms"])
            s.key("Return"); typ("I could of"); poll(lambda: text(s).endswith("I could of"), 10); time.sleep(5)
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
