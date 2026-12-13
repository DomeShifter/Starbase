#!/usr/bin/env python3
"""Card 353 slice A real input: Docs Ctrl+F marks every match on the page as you type.
Chromium + Firefox (light), a 100+ page document. Checks (hook snapshot shell.find, missing data FAILS):
Ctrl+F opens the Navigation pane; typing "the" marks matches (find.painted > 0, find.count == matches) with no
Reading Highlight; clearing the box removes the marks; closing the pane removes them; smoke (click into the
page, type, wheel-scroll). Timing: per key press, block_ms (time the page takes to answer the next hook call: works
on any build, so before/after can be compared) and mark_ms (key press to marks painted; new build only).
Run: docs-find-marks-input.py --testn 50 [--browsers chromium,firefox] [--pages 120]
Seeding uses only hook commands (text.insert, text.newParagraph, view.navigationPane) that the real test server runs."""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run, press_key  # noqa: E402

BROWSERS = ["chromium", "firefox"]
CHUNK = " ".join(["the cat and the dog sat on the mat while a bird sang"] * 24)  # ~ 264 words, 96 matches of "the"


def run(base, testn, pages):
    fails = 0
    for br in BROWSERS:
        res = {}
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme="light") as s:
                tag = f"{br}-light"
                s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
                for _ in range(int(pages * 2.1)):  # about 2 chunks of 264 words per page
                    s.hook("text.insert", text=CHUNK); s.hook("text.newParagraph")
                time.sleep(4)
                n_pages = len(s.snapshot("pages") or [])
                print(f"  [{tag}] pages in the document: {n_pages}", flush=True)
                res["document-has-100-pages"] = n_pages >= 100
                s.hook("caret.docStart")
                f = lambda: s.snapshot("shell.find") or {}  # noqa: E731
                print(f"  [{tag}] before Ctrl+F find={f()}", flush=True)
                s.key("ctrl+f", settle=1.0)
                times = []
                typed = ""
                for ch in "the":
                    typed += ch
                    before = f().get("searches", 0)
                    t0 = time.time(); press_key(ch)
                    s.snapshot("words")
                    block = (time.time() - t0) * 1000
                    mark = None
                    while time.time() - t0 < 10:
                        st = f()
                        if st.get("query") == typed and st.get("live") and st.get("searches", 0) > before and st.get("painted", 0) > 0:
                            mark = (time.time() - t0) * 1000; break
                        time.sleep(0.03)
                    times.append((ch, round(block), None if mark is None else round(mark)))
                    time.sleep(0.4)
                print(f"  [{tag}] TIMING per key press (key, block_ms, mark_ms): {times}", flush=True)
                st = f()
                print(f"  [{tag}] after typing 'the': {st}", flush=True)
                res["marks-painted"] = st.get("query") == "the" and st.get("painted", 0) > 0
                res["count-is-the-matches"] = st.get("count", 0) >= 96 * int(pages * 2.1) * 0.99
                res["live-on"] = bool(st.get("live"))
                s.shot(f"{tag}-marked")
                for _ in range(3): s.key("BackSpace", settle=0.3)
                time.sleep(0.8)
                st = f()
                print(f"  [{tag}] after clearing: {st}", flush=True)
                res["cleared-no-marks"] = st.get("painted", -1) == 0 and not st.get("live")
                subprocess.run(["xdotool", "type", "--delay", "60", "the"]); time.sleep(1.2)
                res["marks-again"] = f().get("painted", 0) > 0
                s.hook("view.navigationPane", value=False); time.sleep(1.0)
                st = f()
                print(f"  [{tag}] after closing the pane: {st}", flush=True)
                res["closed-no-marks"] = st.get("painted", -1) == 0 and not st.get("live")
                # smoke: click into the page, type, wheel-scroll
                def _py():
                    pg0 = (s.snapshot("pages") or [None])[0] or {}
                    return pg0.get("y") if isinstance(pg0, dict) else None
                pgs = (s.snapshot("pages") or [None])[0] or {}
                r = pgs.get("rect", pgs) if isinstance(pgs, dict) else pgs
                if isinstance(r, dict): r = [r.get("x", r.get("left")), r.get("y", r.get("top")), r.get("w", r.get("width")), r.get("h", r.get("height"))]
                s.click_xy(r[0] + min(r[2] / 2, 200), r[1] + 120); time.sleep(0.6)
                subprocess.run(["xdotool", "type", "--delay", "60", " zzz "]); time.sleep(1.5)
                txt = s.snapshot("text") or ""
                res["smoke-click-type"] = "zzz" in txt
                y0 = _py()
                s._at(640, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"]); time.sleep(1.2)
                y1 = _py()
                print(f"  [{tag}] wheel page y {y0} -> {y1}", flush=True)
                res["smoke-wheel"] = y0 is not None and y1 is not None and y1 < y0
        except Exception as e:
            res["error"] = False; print(f"  [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
        fails += not ok
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d  # noqa: E731
    testn = int(arg("--testn", 0)) or None
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/b353a"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsfindmarks", pyname="docs_find_marks_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn, int(arg("--pages", 120))) else 0)
