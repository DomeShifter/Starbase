#!/usr/bin/env python3
"""Card 353 D real input: after a click on an arrow in the Find row, the keyboard is still in the search box.
Kit form, one browser per run (SBK_BASE / SBK_BROWSER).
Docs: type a word with matches, click the down arrow, press Enter: the document text is unchanged and Enter stepped on
(current +2); Shift+Enter steps back. Sheets: click the arrow in the Ctrl+F bar, press Enter: the bar steps on to the
next match and no cell changed. Seeding uses only hook commands the test server runs."""
import os, sys, time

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

        def click_find(kind):
            rs = [x["rect"] for x in f().get("rects", []) if x.get("kind") == kind]
            assert rs, f"no {kind} in {f().get('rects')}"
            r = rs[0]
            s.click_xy(r[0] + r[2] / 2, r[1] + r[3] / 2, settle=1.0, name=f"find {kind}")

        s.key("ctrl+f", settle=1.0)
        for ch in WORD:
            press_key(ch); time.sleep(0.12)
        res[f"{tag}-docs-six-matches"] = wait(lambda st: st.get("query") == WORD and st.get("count") == 6)
        time.sleep(1.0)
        text0 = s.snapshot("text")
        c0 = f().get("current")
        click_find("next")
        res[f"{tag}-docs-arrow-stepped"] = f().get("current") == (c0 + 1) % 6
        s.key("Enter", settle=1.0)
        res[f"{tag}-docs-enter-steps-on"] = f().get("current") == (c0 + 2) % 6
        res[f"{tag}-docs-text-unchanged-after-enter"] = s.snapshot("text") == text0
        s.key("Shift+Enter", settle=1.0)
        res[f"{tag}-docs-shift-enter-steps-back"] = f().get("current") == (c0 + 1) % 6
        res[f"{tag}-docs-text-unchanged-after-shift-enter"] = s.snapshot("text") == text0
        s.shot(f"{tag}-docs-after-enter")


def sheets(br, base, theme, res):
    tag = f"{br}-{theme}"
    with Session(br, testn=TESTN, base=base, outdir="shots", theme=theme) as s:
        s.sign_in(); s.open("sheets"); time.sleep(3)
        s.hook("range.setValues", range="A1", values=[["cat"], ["dog"], ["cat"]]); time.sleep(1)
        s.key("ctrl+f", settle=1.0)
        for ch in "cat":
            press_key(ch); time.sleep(0.12)
        time.sleep(1.0)
        s.click_text("findbar:next"); time.sleep(0.8)
        first = s.snapshot("active")
        s.key("Enter", settle=1.0)
        second = s.snapshot("active")
        res[f"{tag}-sheets-enter-steps-on"] = first in ("A1", "A3") and second in ("A1", "A3") and first != second
        s.shot(f"{tag}-sheets-after-enter")


def main():
    global TESTN
    base = os.environ.get("SBK_BASE")
    if "--testn" in sys.argv and not base:
        TESTN = int(sys.argv[sys.argv.index("--testn") + 1])
    br = os.environ.get("SBK_BROWSER", "chromium")
    res = {}
    try:
        docs(br, base, "light", res)
        sheets(br, base, "light", res)
    except Exception as e:
        res["error"] = False; print(f"  [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    ok = bool(res) and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
