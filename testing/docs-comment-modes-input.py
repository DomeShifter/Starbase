#!/usr/bin/env python3
"""Docs View > Comments options (four choices) and the side-bar click, with real input.
Args: BASE_URL --browser chromium|firefox [--size 1600x900] [--shots DIR]
Needs the shared click library starbase_ui (STARBASE_UI_DIR or ~/.claude/tools).
Uses the StarDocs test hook: commentsMode, commentsPaneOpen, balloons (cards and icons right of the page),
paneCards (side-bar cards), shownComment (the highlighted comment), pages. Menu entries are clicked by
their house target names (their labels)."""
import sys, os, json, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/dcm-in", pyname="p.py", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http")); br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
W, H = map(int, (args[args.index("--size") + 1] if "--size" in args else "1600x900").split("x"))
tag = f"{br} {W}x{H}"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{tag}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
ICON_MAX = 40  # an icon is 28 wide, a card 280
with U.Session(br, base=base, outdir="shots") as s:
    s.ctx.close()
    if br == "chromium":
        s.b.close(); s.b = s.pw.chromium.launch(headless=False, args=[f"--window-size={W},{H + 87}", "--window-position=0,0"])
        s.ctx = s.b.new_context(no_viewport=True)
    else:
        s.ctx = s.b.new_context(viewport={"width": W, "height": H})
    s.pg = s.ctx.new_page()
    s.sign_in("ada"); s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    def shell():
        """The hook state, with the shell's own fields (commentsMode, commentsPaneOpen) at the top level."""
        st = s.snapshot(); return {**st, **(st.get("shell") or {})}
    call = lambda e: s._call("stardocs." + e)
    def choose(label):
        s.click_text("menu:View"); time.sleep(0.6); s.click_text("Comments options"); time.sleep(0.6); s.shot(f"menu-before-{label.split()[0].lower()}-{br}"); s.click_text(label); time.sleep(1.2)
        return shell()
    def rects(st): return [c["rect"] for c in (st.get("balloons") or [])]
    # A long document: a comment near the top and one far down, so the side-bar click has to scroll.
    call('type("First line with a note.")')
    for _ in range(60): s.key("Return")
    call('type("Last line with a note.")')
    s.hook("caret.docStart"); s.key("shift+End"); s.hook("review.newComment", text="Top comment"); time.sleep(1); s.key("Escape")
    s.hook("caret.docEnd"); s.key("shift+Home"); s.hook("review.newComment", text="Bottom comment"); time.sleep(1); s.key("Escape")
    s.shot(f"expand-bottom-{br}")  # the far comment's text has its fill too
    s.hook("caret.docStart"); time.sleep(1)
    st = shell(); page = (st.get("pages") or [[0, 0, 0, 0]])[0]
    check("starts expanded", st.get("commentsMode") == "commentsExpand", st.get("commentsMode"))
    s.click_xy(page[0] + page[2] / 2, page[1] + 300); time.sleep(0.8)  # caret off the commented text
    # 1. Expand comments: full cards right of the page.
    st = choose("Expand comments"); r = rects(st)
    check("expand: mode", st.get("commentsMode") == "commentsExpand" and not st.get("commentsPaneOpen"), st.get("commentsMode"))
    check("expand: a card right of the page", any(x[2] > 200 and x[0] >= page[0] + page[2] - 1 for x in r), r)
    s.shot(f"expand-{br}")
    # 2. Minimise comments: icons only; the card opens while the pointer is on the icon, and shuts after.
    st = choose("Minimise comments"); r = rects(st)
    page = (st.get("pages") or [page])[0]  # the page moves to the middle when the cards go
    check("minimise: mode", st.get("commentsMode") == "commentsMinimise" and not st.get("commentsPaneOpen"), st.get("commentsMode"))
    check("minimise: only icons", bool(r) and all(x[2] < ICON_MAX for x in r), r)
    check("minimise: icon at the page's right edge", bool(r) and all(abs(x[0] - (page[0] + page[2])) < 40 for x in r), (page, r))
    s.shot(f"minimise-{br}")
    if r:
        x = r[0]; s.pg.mouse.move(x[0] + x[2] / 2, x[1] + x[3] / 2); time.sleep(1.2)
        r2 = rects(s.snapshot()); check("minimise: hover opens the card", any(c[2] > 200 for c in r2), r2)
        s.shot(f"minimise-hover-{br}")
        card = next((c for c in r2 if c[2] > 200), None)
        if card:
            s.pg.mouse.move(card[0] + card[2] / 2, card[1] + card[3] / 2); time.sleep(1)
            r3 = rects(s.snapshot()); check("minimise: card stays while the pointer is on it", any(c[2] > 200 for c in r3), r3)
        s.pg.mouse.move(page[0] + page[2] / 2, page[1] + 300); time.sleep(1.2)
        r4 = rects(s.snapshot()); check("minimise: card shuts when the pointer leaves", bool(r4) and all(c[2] < ICON_MAX for c in r4), r4)
    # 3. Hide comments: nothing right of the page (look at the shot: no highlight behind the text either).
    st = choose("Hide comments")
    check("hide: mode", st.get("commentsMode") == "commentsHide" and not st.get("commentsPaneOpen"), st.get("commentsMode"))
    check("hide: no cards or icons", not rects(st), rects(st)); check("hide: no side-bar cards", not st.get("paneCards"), st.get("paneCards"))
    s.shot(f"hide-{br}")
    # 4. Show comment side-bar: nothing right of the page, both comments listed in the side-bar.
    st = choose("Show comment side-bar"); pc = st.get("paneCards") or []
    check("side-bar: mode", st.get("commentsMode") == "commentsSideBar" and st.get("commentsPaneOpen") is True, st.get("commentsMode"))
    check("side-bar: no cards or icons beside the page", not rects(st), rects(st))
    check("side-bar: lists both comments", len(pc) >= 2, pc)
    s.shot(f"sidebar-{br}")
    # #33: a click on the comment's TEXT (middle of the card) highlights it on the page and scrolls there.
    if len(pc) >= 2:
        bottom = max(pc, key=lambda c: c["rect"][1]); top = min(pc, key=lambda c: c["rect"][1])
        before = s.snapshot().get("pages")
        b = bottom["rect"]; s.click_xy(b[0] + b[2] / 2, b[1] + b[3] / 2); time.sleep(1.5)
        st = s.snapshot()
        check("side-bar click: highlights that comment", st.get("shownComment") == bottom["id"], st.get("shownComment"))
        check("side-bar click: the page scrolled to it", st.get("pages") != before, (before, st.get("pages")))
        s.shot(f"sidebar-click-bottom-{br}")
        mid = st.get("pages")
        pc = s.snapshot().get("paneCards") or []; top = next((c for c in pc if c["id"] == top["id"]), top)
        t = top["rect"]; s.click_xy(t[0] + t[2] / 2, t[1] + t[3] - 24); time.sleep(1.5)  # its reply box
        st = s.snapshot()
        check("side-bar click (reply box): highlights the other comment", st.get("shownComment") == top["id"], st.get("shownComment"))
        check("side-bar click: the page scrolled back", st.get("pages") != mid, (mid, st.get("pages")))
        s.shot(f"sidebar-click-top-{br}")
    # Remembered per browser: reload and the choice (Minimise) is still set; then leave things expanded.
    choose("Minimise comments"); url = s.pg.url
    s.pg.goto(url if "test" in url else url + "&test", wait_until="commit"); time.sleep(6)
    st = shell(); check("reload keeps the choice", st.get("commentsMode") == "commentsMinimise", st.get("commentsMode"))
    choose("Expand comments")
print("RESULT", tag, ("FAIL " + ", ".join(fails)) if fails else "ALL PASS", flush=True)
sys.exit(1 if fails else 0)
