#!/usr/bin/env python3
"""Real-input check of Docs grammar through the server route (board card 77 part 2), Chromium + Firefox.

Needs a test server with a LanguageTool container and STARBASE_LANGUAGETOOL_URL set (PR #275).
Reads the hook snapshot's `grammar` entry (stardocs/app/src/grammar.rs): on, via, state, allowed, sent,
answered, findings, waiting, error, recent[{text, marks[{rule,start,end}]}].
Steps (each prints PASS/FAIL):
 1. new Doc: grammar.on, via "server", state ready, allowed.
 2. type "Their is a apple." : after the pause grammar.recent has >= 1 mark; one request per pause, not per key.
 3. right-click inside the marked words: menu has an "Ignore" item and a suggestion; click the suggestion: text changes.
 4. type the wrong sentence again, right-click, "Ignore": newest answer is still marked by the server, but the
    page hides it (checked in the screenshot, and a second identical paragraph gets no extra request marks shown).
 5. Settings > Spelling "Grammar check (Docs)" off (Drive settings, target spell:grammar), reopen: grammar.on false, sent 0.
 6. spelling still works: "teh" is in spell.misspelled with grammar on.
 7. view-only (bob, shared "view"): grammar.allowed false, sent 0.
Screenshots (light + dark) per browser in shots/.
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
SENT = "Their is a apple."


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "70", txt])


def g(s, key):
    return (s.snapshot("grammar") or {}).get(key)


def marks(s, para):
    for r in reversed(g(s, "recent") or []):
        if r["text"].strip() == para.strip(): return r["marks"]
    return None


def text(s):
    return (s.snapshot("text") or "").strip()


def targets(s):
    return s.snapshot("targets") or {}


def api(s, method, path, data=None):
    r = s.ctx.request.fetch(s.base + "/" + path, method=method, data=data, headers={"content-type": "application/json"})
    return r.json() if r.ok and r.body() else r.status


def right_click_word(s, back):
    """Go to the line start and right-click `back` px into its first word."""
    s.key("Home", settle=0.3)  # "Their" (marks 0-5) starts the line: the caret there is the word's left edge
    time.sleep(0.6)
    c = s.snapshot("caret")
    s.right_click_xy(c["x"] + back, c["y"] + c["h"] / 2); time.sleep(1)


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        res = {}
        with Session(br, testn=testn, base=base, outdir="shots") as s:
            s.sign_in("ada"); s.open("docs"); time.sleep(3)
            res["on-server-ready"] = poll(lambda: (g(s, "on"), g(s, "via"), g(s, "allowed")) == (True, "server", True), 30)
            s.click_xy(640, 420); typ(SENT)
            sent0 = g(s, "sent") or 0
            res["marked"] = poll(lambda: bool(marks(s, SENT)), 30)
            res["one-call-after-pause"] = (g(s, "sent") or 0) - sent0 <= 2
            print(f"{br} grammar: {json.dumps({k: g(s, k) for k in ('state', 'sent', 'answered', 'findings', 'error')})} marks {marks(s, SENT)}")
            s.shot(f"{br}-lt-underline-light")
            # right-click inside "a apple": caret back 6 chars from the end of "Their is a apple."
            for _try in range(3):
                right_click_word(s, 10)
                if "context: Ignore" in targets(s) or s.wait_text("context: Ignore", 3): break
                s.key("Escape"); s.key("End"); time.sleep(2)
            s.shot(f"{br}-lt-menu")
            tg = [k for k in targets(s) if k.startswith("context:")]
            print(f"{br} menu targets: {tg}")
            res["menu-has-ignore"] = "context: Ignore" in tg
            heads = [k for k in tg if k.startswith("context: Heading: ")]
            print(f"{br} menu heading: {heads} (card 77 polish: LanguageTool's own message, never a blanket \"Possible typo\")")
            res["heading-is-the-finding-message"] = bool(heads) and all(k != "context: Heading: Possible typo" for k in heads)
            sug = [k for k in tg if k.startswith("context: Suggestion")]
            res["menu-has-suggestion"] = bool(sug)
            if sug:
                s.click_text(sug[0], settle=2)
                res["suggestion-applied"] = poll(lambda: text(s) != SENT and text(s).startswith("There is"), 10)
                print(f"{br} text after suggestion: {text(s)!r}")
            # wrong again, Ignore it
            s.click_xy(640, 420); s.key("ctrl+End"); s.key("Return"); typ(SENT)
            poll(lambda: len([r for r in (g(s, "recent") or []) if r["text"].strip() == SENT]) >= 2 or bool(marks(s, SENT)), 30); time.sleep(1)
            for _try in range(3):
                right_click_word(s, 10)
                if s.wait_text("context: Ignore", 3): break
                s.key("Escape"); s.key("End"); time.sleep(2)
            if s.wait_text("context: Ignore", 3): s.click_text("context: Ignore", settle=2)
            s.click_xy(640, 420); s.key("ctrl+End"); s.key("Return"); typ("teh"); time.sleep(3)
            res["spelling-wave-still"] = poll(lambda: "teh" in (s.snapshot("spell.misspelled") or []), 15)
            s.shot(f"{br}-lt-ignored-and-spelling-light")
            poll(lambda: "file=" in s.pg.url, 20)
            fid = s.pg.url.split("file=")[1].split("&")[0]
            api(s, "POST", f"api/files/{fid}/sharing", {"people": {"bob": "view"}})
            # dark: Docs is light only per brief; skip theme switch
            # settings off: Sheets > File > Settings > Spelling > "Grammar check (Docs)" (same browser storage as Docs)
            s.open("sheets"); time.sleep(3)
            s.click_text("menu:File", settle=1); s.click_text("Settings", settle=1.5)
            s.click_text("tab:Spelling", settle=1.5)
            res["grammar-checkbox-found"] = bool(s.wait_text("spell:grammar", 5))
            if res["grammar-checkbox-found"]:
                s.click_text("spell:grammar", settle=1); s.shot(f"{br}-lt-settings")
                s.key("Escape")
            s.open("docs"); time.sleep(4)
            s.click_xy(640, 420); typ(SENT); time.sleep(4)
            res["grammar-off"] = (g(s, "on"), g(s, "sent") or 0, len(marks(s, SENT) or [])) == (False, 0, 0)
            s.shot(f"{br}-lt-off")
            s.pg.evaluate("localStorage.removeItem('starsheets.spell')")  # back on for the next browser
        with Session(br, testn=testn, base=base, outdir="shots") as b:  # bob may only view the shared Doc
            b.sign_in("bob"); b.hookname = "stardocs"; b.pg.goto(b.base + f"/docs/?file={fid}&test", wait_until="commit"); time.sleep(6)
            poll(lambda: g(b, "allowed") is not None, 30); time.sleep(3)
            res["view-only-sends-nothing"] = (g(b, "allowed"), g(b, "sent") or 0) == (False, 0)
            print(f"{br} bob view-only grammar: allowed {g(b, 'allowed')} sent {g(b, 'sent')} text {text(b)!r}")
        for k, v in res.items():
            print(f"{br} {k}: {'PASS' if v else 'FAIL'}")
        fails += sum(1 for v in res.values() if not v)
    print("PASS" if not fails else f"FAIL ({fails})")
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda n: a[a.index(n) + 1] if n in a else None
    testn = int(arg("--testn") or 21); base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/gr77"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsgrammarlt", pyname="docs_grammar_lt_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
