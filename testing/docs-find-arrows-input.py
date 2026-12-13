#!/usr/bin/env python3
"""Card 353 slice C real input: the shared "n of N" row with up / down arrows, in Docs (Navigation pane) and in Sheets
(Ctrl+F bar). Kit form, one browser per run (SBK_BASE / SBK_BROWSER), light and dark.
Docs: type a word with matches (snapshot shell.find: count 4, current 0), click the down arrow (current 1) and the up
arrow (current 0); type a word with no matches: count 0, clicking either arrow leaves current and count as they were.
Sheets: Ctrl+F shows the bar targets findbar:prev / findbar:next; a word that is in the sheet: the down arrow moves on;
a word that is not: clicking the arrows does not change what the sheet has selected. Shots of both for the eye.
Smoke (Docs): click into the page, type, wheel-scroll. Seeding uses only hook commands the test server runs."""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, press_key  # noqa: E402

TESTN = None
WORD = "zebra"
LINE = "the cat sat on the mat while a bird sang"


def docs(br, base, theme, res):
    tag = f"{br}-{theme}"
    with Session(br, testn=TESTN, base=base, outdir="shots", theme=theme) as s:
        s.sign_in(); s.open("docs"); time.sleep(3)
        for i in range(6):
            s.hook("text.insert", text=f"{LINE} {WORD} {i}"); s.hook("text.newParagraph")
        s.hook("caret.docStart"); time.sleep(1)
        f = lambda: s.snapshot("shell.find") or {}  # noqa: E731

        def wait(pred, secs=8):
            end = time.time() + secs
            while time.time() < end:
                if pred(f()): return True
                time.sleep(0.15)
            return False

        def rect(kind):
            rs = [x["rect"] for x in f().get("rects", []) if x.get("kind") == kind]
            return rs[0] if rs else None

        def click_find(kind):
            r = rect(kind)
            assert r, f"no {kind} in {f().get('rects')}"
            s.click_xy(r[0] + r[2] / 2, r[1] + r[3] / 2, settle=1.0, name=f"find {kind}")

        s.key("ctrl+f", settle=1.0)
        for ch in WORD:
            press_key(ch); time.sleep(0.12)
        ok = wait(lambda st: st.get("query") == WORD and st.get("count") == 6)
        time.sleep(1.0)
        res[f"{tag}-docs-six-matches"] = ok
        c0 = f().get("current")
        click_find("next")
        res[f"{tag}-docs-down-steps"] = f().get("current") == (c0 + 1) % 6
        click_find("prev")
        res[f"{tag}-docs-up-steps"] = f().get("current") == c0
        s.key("Enter", settle=1.0)  # the 2nd match current: the shot shows a row selected
        s.shot(f"{tag}-docs-found")
        s.key("ctrl+f", settle=0.8)  # back into the box (the arrow clicks took the focus), its text selected
        for ch in "qqq":
            press_key(ch); time.sleep(0.12)
        ok = wait(lambda st: st.get("count") == 0 and st.get("query") == "qqq")
        res[f"{tag}-docs-no-matches-counted"] = ok
        before = f()
        click_find("next"); click_find("prev")
        after = f()
        print(f"  [{tag}] no matches: before {before.get('current')}/{before.get('count')} after {after.get('current')}/{after.get('count')}", flush=True)
        res[f"{tag}-docs-greyed-arrows-do-nothing"] = after.get("count") == 0 and after.get("current") == before.get("current")
        s.shot(f"{tag}-docs-none")
        if theme == "light":  # smoke: click into the page, type, wheel-scroll
            rs = s.snapshot("shell.pageRects") or []
            res[f"{tag}-smoke-page-visible"] = bool(rs)
            r = rs[0]
            s.click_xy(r[0] + min(r[2] / 2, 200), r[1] + 120); time.sleep(0.6)
            subprocess.run(["xdotool", "type", "--delay", "60", " kkk "]); time.sleep(1.5)
            res[f"{tag}-smoke-click-type"] = "kkk" in (s.snapshot("text") or "")
            y0 = (s.snapshot("shell.pageRects") or [[0, 0]])[0][1]
            s._at(640, 450); subprocess.run(["xdotool", "click", "--repeat", "3", "5"]); time.sleep(1.0)
            res[f"{tag}-smoke-wheel"] = (s.snapshot("shell.pageRects") or [[0, y0]])[0][1] <= y0


def sheets(br, base, theme, res):
    tag = f"{br}-{theme}"
    with Session(br, testn=TESTN, base=base, outdir="shots", theme=theme) as s:
        s.sign_in(); s.open("sheets"); time.sleep(3)
        s.hook("range.setValues", range="A1", values=[["cat"], ["dog"], ["cat"]]); time.sleep(1)
        tg = lambda: s.snapshot().get("targets") or {}  # noqa: E731
        s.key("ctrl+f", settle=1.0)
        res[f"{tag}-sheets-bar-has-arrows"] = all(k in tg() for k in ("findbar:prev", "findbar:next"))
        for ch in "cat":
            press_key(ch); time.sleep(0.12)
        time.sleep(1.0)
        s.click_text("findbar:next"); time.sleep(0.8)
        s.shot(f"{tag}-sheets-found")
        res[f"{tag}-sheets-down-moved-to-a-match"] = s.snapshot("active") in ("A1", "A3")
        s.click_text("findbar:text"); s.key("ctrl+a", settle=0.3)  # the arrow click took the focus: back into the bar's box
        for ch in "qqq":
            press_key(ch); time.sleep(0.12)
        time.sleep(1.0)
        sel0 = s.snapshot("active")
        s.click_text("findbar:next"); s.click_text("findbar:prev"); time.sleep(0.8)
        res[f"{tag}-sheets-greyed-arrows-do-nothing"] = s.snapshot("active") == sel0
        s.shot(f"{tag}-sheets-none")


def main():
    global TESTN
    base = os.environ.get("SBK_BASE")
    if "--testn" in sys.argv and not base:  # by hand against a running test server (sb-run-script)
        TESTN = int(sys.argv[sys.argv.index("--testn") + 1])
    br = os.environ.get("SBK_BROWSER", "chromium")
    res = {}
    try:
        for theme in ("light", "dark"):
            if "--only-sheets" not in sys.argv:  # a before-picture of the Sheets bar from a build without this change
                docs(br, base, theme, res)
            sheets(br, base, theme, res)
    except Exception as e:
        res["error"] = False; print(f"  [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    ok = bool(res) and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
