#!/usr/bin/env python3
"""Card 353 slice B real input: Docs Find, the chosen match. Chromium + Firefox (light), a 100+ page document.
A word with 4 matches (the first on page 1, three on the last page) so stepping moves the page a long way.
Checks (hook snapshot shell.find, missing data FAILS): Ctrl+F then typing marks all 4 (find.painted) and exactly one is
the strong one (find.painted_current == 1); with the cursor after the last match the first is current and the page
scrolled back to it; Enter / Shift+Enter step and wrap (n of N through find.current) and scroll the page; the up / down
arrows and a click on a list row (their rects come from find.rects) make that match current and scroll to it;
smoke (click into the page, type, wheel-scroll).
Run through the browser kit (SBK_BASE/SBK_BROWSER), one browser per run; --pages N (default 170, about 112 pages).
Seeding uses only hook commands (text.insert, text.newParagraph, caret.docStart/docEnd) that the real test server runs."""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, press_key  # noqa: E402

BROWSERS = ["chromium", "firefox"]
CHUNK = " ".join(["the cat and the dog sat on the mat while a bird sang"] * 24)
WORD = "zebra"


def run(base, testn, pages):
    fails = 0
    for br in BROWSERS:
        res = {}
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme="light") as s:
                tag = f"{br}-light"
                s.sign_in(); s.open("docs"); time.sleep(3)
                for _ in range(int(pages * 2.1)):
                    s.hook("text.insert", text=CHUNK); s.hook("text.newParagraph")
                for i in range(3):
                    s.hook("text.insert", text=f"{WORD} at the end {i}"); s.hook("text.newParagraph")
                s.hook("caret.docStart"); s.hook("text.insert", text=f"{WORD} at the very top"); s.hook("text.newParagraph")
                s.hook("caret.docEnd")
                time.sleep(4)
                n_pages = len(s.snapshot("pages") or [])
                print(f"  [{tag}] pages in the document: {n_pages}", flush=True)
                res["document-has-100-pages"] = n_pages >= 100
                f = lambda: s.snapshot("shell.find") or {}  # noqa: E731

                def py():  # the first page's top edge on screen: moves when the view scrolls
                    rs = s.snapshot("shell.pageRects") or []
                    return rs[0][1] if rs else None

                def wait(pred, secs=8):
                    end = time.time() + secs
                    while time.time() < end:
                        if pred(f()): return True
                        time.sleep(0.15)
                    return False

                def rect(kind, n=0):
                    rs = [x["rect"] for x in f().get("rects", []) if x.get("kind") == kind]
                    return rs[n] if len(rs) > n else None

                def click_find(kind, n=0):
                    r = rect(kind, n)
                    assert r, f"no {kind} {n} in {f().get('rects')}"
                    s.click_xy(r[0] + r[2] / 2, r[1] + r[3] / 2, settle=1.0, name=f"find {kind} {n}")

                s.key("ctrl+f", settle=1.0)
                for ch in WORD:
                    press_key(ch); time.sleep(0.12)
                ok = wait(lambda st: st.get("query") == WORD and st.get("live") and st.get("count") == 4 and st.get("painted", 0) > 0)
                time.sleep(1.0)
                st = f()
                print(f"  [{tag}] after typing {WORD!r}: {st}", flush=True)
                res["four-matches-marked"] = ok and st.get("painted", 0) >= 1
                res["one-strong-mark"] = st.get("painted_current") == 1
                res["first-is-current"] = st.get("current") == 0
                y = py()
                print(f"  [{tag}] page y after search from the end: {y}", flush=True)
                res["scrolled-to-first-match"] = y is not None and y > -300
                s.shot(f"{tag}-found")
                s.key("Enter", settle=1.2)
                st = f(); y = py()
                print(f"  [{tag}] Enter: current {st.get('current')} page y {y}", flush=True)
                res["enter-next"] = st.get("current") == 1 and y is not None and y < -3000 and st.get("painted_current") == 1
                s.key("Shift+Enter", settle=1.2)
                st = f(); y = py()
                res["shift-enter-prev"] = st.get("current") == 0 and y is not None and y > -300
                s.key("Shift+Enter", settle=1.2)
                st = f()
                res["wraps-up-to-last"] = st.get("current") == 3
                s.key("Enter", settle=1.2)
                st = f()
                res["wraps-down-to-first"] = st.get("current") == 0
                click_find("next")
                res["arrow-down"] = f().get("current") == 1
                click_find("prev")
                res["arrow-up"] = f().get("current") == 0
                click_find("row", 2); y = py()
                st = f()
                print(f"  [{tag}] row 2 clicked: current {st.get('current')} page y {y}", flush=True)
                res["row-click-current"] = st.get("current") == 2 and st.get("painted_current") == 1
                res["row-click-scrolls"] = y is not None and y < -3000
                s.shot(f"{tag}-row-clicked")
                click_find("row", 0); y = py()
                res["row-click-back"] = f().get("current") == 0 and y is not None and y > -300
                # step time at about 25.7k matches ("the" is 3 of every 12 words of the seed text): each Enter must reach its match
                s.key("ctrl+f", settle=1.0)  # back into the search box, its text selected
                for ch in "the":
                    press_key(ch); time.sleep(0.12)
                ok = wait(lambda st: st.get("query") == "the" and st.get("live") and st.get("count", 0) >= 20000, secs=40)
                time.sleep(2.0)
                st = f(); c0 = st.get("current")
                print(f"  [{tag}] 'the': count {st.get('count')} current {c0}", flush=True)
                res["many-matches-found"] = ok and c0 is not None
                steps = []
                prev = c0 or 0
                for k in range(10):
                    t0 = time.time(); press_key("Enter")
                    reached = False
                    while time.time() - t0 < 5.0:
                        cur = f().get("current")
                        if cur == (prev + 1) % max(st["count"], 1):
                            reached = True; break
                        time.sleep(0.005)
                    steps.append(round((time.time() - t0) * 1000) if reached else None)
                    prev = cur if reached else prev
                    time.sleep(0.3)
                print(f"  [{tag}] STEP-MS at {st.get('count')} matches (Enter to current changed, polled): {steps}", flush=True)
                res["every-enter-reached-its-match"] = all(x is not None for x in steps)
                done = sorted(x for x in steps if x is not None)
                # 13 Dec: the times are POLLED (~50 ms granularity), so the bound allows one poll on top of the ~100 ms target.
                # Before the visible-rows fix a step took >2000 ms and some never arrived.
                res["step-median-under-150ms-polled"] = bool(done) and done[len(done) // 2] <= 150
                res["step-max-under-300ms"] = bool(done) and done[-1] <= 300
                s.key("ctrl+f", settle=0.5)
                for ch in "qqq":
                    press_key(ch); time.sleep(0.1)
                time.sleep(1.0)
                # smoke: click into the page, type, wheel-scroll
                rs = s.snapshot("shell.pageRects") or []
                r = rs[0] if rs else None
                res["smoke-page-visible"] = bool(r)
                s.click_xy(r[0] + min(r[2] / 2, 200), r[1] + 120); time.sleep(0.6)
                subprocess.run(["xdotool", "type", "--delay", "60", " qqq "]); time.sleep(1.5)
                res["smoke-click-type"] = "qqq" in (s.snapshot("text") or "")
                y0 = py()
                s._at(640, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"]); time.sleep(1.2)
                y1 = py()
                print(f"  [{tag}] wheel page y {y0} -> {y1}", flush=True)
                res["smoke-wheel"] = y0 is not None and y1 is not None and y1 < y0
        except Exception as e:
            res["error"] = False; print(f"  [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
        fails += not ok
    return fails


def main():
    # Kit form (as the other *-input.py): the kit sets SBK_BASE and SBK_BROWSER, one browser per run.
    base = os.environ.get("SBK_BASE")
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    BROWSERS[:] = [pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")]
    pages = int(sys.argv[sys.argv.index("--pages") + 1]) if "--pages" in sys.argv else 170
    sys.exit(1 if run(base, None, pages) else 0)


if __name__ == "__main__":
    main()
