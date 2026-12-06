#!/usr/bin/env python3
"""Card 282: a long comment's card opens to its full text on a click anywhere on it (its text too,
not only the avatar). Args: BASE_URL --browser chromium|firefox [--size 1280x800] [--shots DIR].
Test hook fields used: balloons {id, rect}, shownComment. Main: the click on the text leaves the card cut
(FAIL); branch: the card is selected and taller (PASS). Not run in a browser by the builder beyond Chromium."""
import sys, os, json, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/dce-in", pyname="p.py", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http")); br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
W, H = map(int, (args[args.index("--size") + 1] if "--size" in args else "1280x800").split("x"))
theme = args[args.index("--theme") + 1] if "--theme" in args else "light"
tag = f"{br} {W}x{H} {theme}"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{tag}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
def hit(a, b):  # [x, y, w, h] rects intersect (more than a hairline)
    return a[0] < b[0] + b[2] - 1 and b[0] < a[0] + a[2] - 1 and a[1] < b[1] + b[3] - 1 and b[1] < a[1] + a[3] - 1
with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("ada"); s.pg.emulate_media(color_scheme=theme); s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    call = lambda e: s._call("stardocs." + e)
    call('type("Budget notes for the made-up trip.")'); s.key("Return"); s.key("Return");  # xdotool keysym ("Enter" is ignored: one paragraph)
    call('type("Second paragraph of plain body text, with no comment.")')
    s.hook("caret.docStart"); s.key("shift+End")
    long = " ".join(f"Sentence {i} of a deliberately long made-up comment about the picnic plan." for i in range(1, 9))
    s.hook("review.newComment", text=long); time.sleep(1)
    s.key("Escape"); time.sleep(0.5)
    # A new comment is selected (as in Google Docs). Locate comment-free text from the caret, not a
    # guessed offset: the end of paragraph 2 (away), the start of paragraph 1 (the commented words).
    s.hook("caret.docEnd"); time.sleep(0.5); ce = s.snapshot().get("caret")
    s.hook("caret.docStart"); time.sleep(0.5); cs = s.snapshot().get("caret")
    away = (ce["x"] - 40, ce["y"] + ce["h"] / 2); words = (cs["x"] + 30, cs["y"] + cs["h"] / 2)
    check("paragraph 2 is below the commented paragraph", ce["y"] > cs["y"] + cs["h"], (cs, ce))
    s.click_xy(*away); time.sleep(1)
    st = s.snapshot(); cards = st.get("balloons") or []
    check("a card shows", bool(cards), cards)
    if cards:
        cid, r = cards[0]["id"], cards[0]["rect"]
        check("no card is selected yet", st.get("shownComment") != cid, st.get("shownComment"))
        s.shot(f"cut-{br}-{W}")
        # The TEXT row, not the avatar (top-left): 62 px under the card's top, mid-width.
        s.click_xy(r[0] + r[2] * 0.6, r[1] + 62); time.sleep(1.2)
        st = s.snapshot(); after = [c for c in (st.get("balloons") or []) if c["id"] == cid]
        check("clicking the comment text selects the card", st.get("shownComment") == cid, st.get("shownComment"))
        check("the selected card is taller than the cut one", bool(after) and after[0]["rect"][3] > r[3] + 20, (r, after))
        s.shot(f"full-{br}-{W}")
        # B: deselect, then click the commented words in the page: the card shows in full.
        s.click_xy(*away); time.sleep(1)
        st = s.snapshot(); cut = [c for c in (st.get("balloons") or []) if c["id"] == cid]
        check("B: card is cut again after clicking away", bool(cut) and cut[0]["rect"][3] < after[0]["rect"][3] - 20, (cut, after))
        s.click_xy(*words); time.sleep(1.2)
        st = s.snapshot(); b = [c for c in (st.get("balloons") or []) if c["id"] == cid]
        check("B: clicking the commented words selects it in full", st.get("shownComment") == cid and bool(b) and b[0]["rect"][3] > r[3] + 20, (st.get("shownComment"), b))
print("RESULT", tag, ("FAIL " + ", ".join(fails)) if fails else "ALL PASS", flush=True)
sys.exit(1 if fails else 0)
