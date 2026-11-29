#!/usr/bin/env python3
"""Docs View > Comments options (four choices) and the side-bar click, with real input.
Args: BASE_URL --browser chromium|firefox [--size 1600x900] [--shots DIR]
Needs the shared click library starbase_ui (STARBASE_UI_DIR or ~/.claude/tools).
Uses the StarDocs test hook: commentsMode, commentsPaneOpen, balloons (cards and icons right of the page),
paneCards (side-bar cards), shownComment (the highlighted comment), pages. Menu entries are clicked by
their house target names (their labels)."""
import sys, os, json, time, subprocess, zlib, struct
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
def png_rgb(data):
    """Pixels of an 8-bit RGB/RGBA PNG (what the browsers' screenshots are), as (r, g, b) tuples."""
    w, h = struct.unpack(">II", data[16:24]); n = 4 if data[25] == 6 else 3; i = 8; idat = b""
    while i < len(data):
        ln, kind = struct.unpack(">I4s", data[i:i + 8])
        if kind == b"IDAT": idat += data[i + 8:i + 8 + ln]
        i += 12 + ln
    raw = zlib.decompress(idat); prev = bytearray(w * n); out = []; k = 0
    for _ in range(h):
        f = raw[k]; row = bytearray(raw[k + 1:k + 1 + w * n]); k += 1 + w * n
        for x in range(w * n):
            a = row[x - n] if x >= n else 0; b = prev[x]; c = prev[x - n] if x >= n else 0
            if f == 1: row[x] = (row[x] + a) & 255
            elif f == 2: row[x] = (row[x] + b) & 255
            elif f == 3: row[x] = (row[x] + (a + b) // 2) & 255
            elif f == 4:
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                row[x] = (row[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        out += [tuple(row[x:x + 3]) for x in range(0, w * n, n)]; prev = row
    return out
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
    def tint(page, c=None):
        """How many pixels of a line (the caret's, or a remembered one) carry a pale fill (the comment highlight): light, and clearly not grey."""
        c = c or s.snapshot().get("caret") or {}
        if not c: return -1
        clip = {"x": page[0] + 20, "y": c["y"] - 1, "width": page[2] - 40, "height": c["h"] + 2}
        return sum(1 for (r, g, b) in png_rgb(s.pg.screenshot(clip=clip)) if max(r, g, b) > 200 and max(r, g, b) - min(r, g, b) > 10)
    def focus(avoid=None):
        """A real click on the page: after a comment field shuts, real keys reach the document again only then.
        It also drops the selection; `avoid` is a line (caret dict) the click must stay clear of."""
        p = page0(); y = max(p[1], 130) + 300
        if avoid and abs(y - avoid["y"]) < 80: y = avoid["y"] - 160
        s.click_xy(p[0] + p[2] / 2, y); time.sleep(0.6)
    def line(): return dict(s.snapshot().get("caret") or {})
    def page0(): return (s.snapshot().get("pages") or [[0, 0, 0, 0]])[0]
    # A long document: a comment near the top and one far down, so the side-bar click has to scroll.
    call('type("First line with a note.")')
    for _ in range(45): s.key("Return", settle=0.15)
    call('type("Middle line with a note.")')
    for _ in range(15): s.key("Return", settle=0.15)
    call('type("Last line with a note.")')
    s.hook("caret.docStart"); s.key("shift+End"); sel = s.snapshot().get("selectedText")
    s.hook("review.newComment", text="Top comment"); time.sleep(1); s.key("Escape")
    check("forwards selection (Shift+End) holds the line", sel == "First line with a note.", sel)
    s.hook("caret.docStart"); time.sleep(0.8); n = tint(page0()); check("comment made forwards: fill behind its text", n > 200, n)
    # The same on a line selected backwards (caret at its end, Shift+Home), far down the page.
    focus(); s.hook("caret.docEnd"); time.sleep(0.5)
    for _ in range(15): s.key("Up", settle=0.15)
    s.key("End"); s.key("shift+Home"); sel = s.snapshot().get("selectedText")
    check("backwards selection (Shift+Home) holds the line", sel == "Middle line with a note.", sel)
    ln = line(); s.hook("review.newComment", text="Middle comment"); time.sleep(1); s.key("Escape"); focus(ln); time.sleep(0.8)
    n = tint(page0(), ln); check("comment made backwards: fill behind its text", n > 200, n)
    s.shot(f"expand-backwards-{br}")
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
        # A click on the icon opens the full card, and it stays when the pointer leaves.
        x = r4[0] if r4 else x; s.click_xy(x[0] + x[2] / 2, x[1] + x[3] / 2); time.sleep(1)
        s.pg.mouse.move(page[0] + page[2] / 2, page[1] + 300); s._at(page[0] + page[2] / 2, page[1] + 300); time.sleep(1.2)
        r5 = rects(s.snapshot()); check("minimise: a click on the icon opens the full card, which stays", any(c[2] > 200 for c in r5), r5)
        s.shot(f"minimise-click-{br}")
        s.click_xy(page[0] + page[2] / 2, page[1] + 300); time.sleep(0.8)
    # 3. Hide comments: nothing right of the page (look at the shot: no highlight behind the text either).
    st = choose("Hide comments")
    check("hide: mode", st.get("commentsMode") == "commentsHide" and not st.get("commentsPaneOpen"), st.get("commentsMode"))
    check("hide: no cards or icons", not rects(st), rects(st)); check("hide: no side-bar cards", not st.get("paneCards"), st.get("paneCards"))
    s.hook("caret.docStart"); time.sleep(1); n = tint(page0()); check("hide: no fill behind the commented text", n == 0, n)
    s.shot(f"hide-{br}")
    # A comment added while they are hidden shows them again (expanded), with its fill.
    focus(); s.hook("caret.docEnd"); time.sleep(0.5); s.key("Home"); s.key("shift+End"); sel = s.snapshot().get("selectedText")
    ln = line(); s.hook("review.newComment", text="Bottom comment"); time.sleep(1.2); st = shell(); s.shot(f"hide-add-{br}")
    check("hide: a new comment shows comments again", st.get("commentsMode") == "commentsExpand" and any(c[2] > 200 for c in rects(st)), (st.get("commentsMode"), rects(st)))
    s.key("Escape"); focus(ln); time.sleep(0.8); n = tint(page0(), ln); s.shot(f"hide-add-after-{br}"); check("hide: the new comment's text has its fill", sel == "Last line with a note." and n > 200, (sel, n))
    s.hook("caret.docStart"); time.sleep(0.8)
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
        # Typing a reply in that box and a click on its Reply button adds it to the thread.
        n0 = len(s.hook("review.comments"))
        subprocess.run(["xdotool", "type", "--delay", "40", "A reply here"], check=True); time.sleep(0.5); s.shot(f"sidebar-reply-typing-{br}")
        pc2 = s.snapshot().get("paneCards") or []; c = next((c for c in pc2 if c["id"] == top["id"]), top)["rect"]
        s.click_xy(c[0] + c[2] - 54, c[1] + c[3] - 31); time.sleep(1.2)  # the Reply button, bottom right of the card
        cl = s.hook("review.comments"); s.shot(f"sidebar-reply-{br}")
        check("side-bar: a typed reply is added", len(cl) == n0 + 1 and any(x.get("text") == "A reply here" for x in cl), [x.get("text") for x in cl])
        check("side-bar: the reply did not go into the document", "A reply here" not in (s.snapshot().get("text") or ""), "")
    # The comments button (top right) shuts the side-bar: back to the choice before it. From Minimise it opens
    # the side-bar, and the side-bar's own close button goes back to Minimise.
    s.click_text("comments-button"); time.sleep(1.2); st = shell()
    check("comments button shuts the side-bar: back to Expand", st.get("commentsMode") == "commentsExpand" and not st.get("commentsPaneOpen"), st.get("commentsMode"))
    choose("Minimise comments"); s.click_text("comments-button"); time.sleep(1.2); st = shell(); pc = st.get("paneCards") or []
    check("comments button opens the side-bar", st.get("commentsMode") == "commentsSideBar" and st.get("commentsPaneOpen") is True, st.get("commentsMode"))
    s.click_text("menu:View"); time.sleep(0.6); s.click_text("Comments options"); time.sleep(0.8); s.shot(f"menu-tick-sidebar-{br}"); s.key("Escape"); s.key("Escape")
    if pc:
        t = min(pc, key=lambda c: c["rect"][1])["rect"]; s.click_xy(t[0] + t[2] - 15, t[1] - 62); time.sleep(1.2); st = shell()  # the pane's X
        check("side-bar close button: back to Minimise", st.get("commentsMode") == "commentsMinimise" and not st.get("commentsPaneOpen"), st.get("commentsMode"))
        r = rects(st); check("side-bar close button: icons again", sum(1 for x in r if x[2] < ICON_MAX) >= 2, r)  # the comment clicked last may keep its card
        s.shot(f"sidebar-closed-{br}")
    # Docs keeps its light look when the system asks for dark: the fills stay the light ones.
    s.pg.emulate_media(color_scheme="dark"); time.sleep(1.5); choose("Expand comments"); th = s.snapshot().get("theme") or {}
    check("system dark: Docs stays light", th.get("interface") == "light", th); s.shot(f"system-dark-{br}")
    s.pg.emulate_media(color_scheme="light"); time.sleep(1)
    # Remembered per browser: reload and the choice (Minimise) is still set; then leave things expanded.
    choose("Minimise comments"); url = s.pg.url
    s.pg.goto(url if "test" in url else url + "&test", wait_until="commit"); time.sleep(6)
    st = shell(); check("reload keeps the choice", st.get("commentsMode") == "commentsMinimise", st.get("commentsMode"))
    choose("Expand comments")
print("RESULT", tag, ("FAIL " + ", ".join(fails)) if fails else "ALL PASS", flush=True)
sys.exit(1 if fails else 0)
