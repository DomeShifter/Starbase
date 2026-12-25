"""Card 626: Insert > Special characters in Docs with a real keyboard and mouse. Own test server only.
S626_MODE=checks (default): one browser. S626_MODE=pics: pictures, light and dark."""
import json, os, subprocess, sys, time
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
MODE = os.environ.get("S626_MODE") or (sys.argv[1] if len(sys.argv) > 1 else "checks")
fails, seen = [], 0


def check(name, ok, detail=""):
    global seen
    seen += 1
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({str(detail)[:400]})"), flush=True)
    if not ok:
        fails.append(name)


def panel(s):
    p = s.snapshot("characters") or {}
    # x, y, w, h -> the two corners
    fix = lambda r: r and [r[0], r[1], r[0] + r[2], r[1] + r[3]]
    if p.get("rect"):
        p["rect"] = fix(p["rect"])
    for t in p.get("tiles") or []:
        t["rect"] = fix(t["rect"])
    return p


def text(s):
    return (s.snapshot("text") or "").rstrip("\n")


def typ(t, wait=0.6):
    subprocess.run(["xdotool", "type", "--delay", "50", t], check=True)
    time.sleep(wait)


def doc(s, t=""):
    s.open("docs")
    s.click_xy(640, 600, name="the page")
    if t:
        typ(t)


def open_menu(s):
    s.click_text("menu:Insert"); time.sleep(0.6)
    s.click_text("Special characters")
    s.wait_for(lambda: panel(s).get("open"), 10, 0.2)
    time.sleep(0.4)


def tile(s, t):
    for x in panel(s).get("tiles") or []:
        if x["text"] == t:
            r = x["rect"]
            return (r[0] + r[2]) / 2, (r[1] + r[3]) / 2
    return None


def pick(s, t, settle=0.5):
    at = tile(s, t)
    if at is None:
        check(f"{t} is on the screen", False, panel(s)); return
    s.click_xy(*at, settle=settle, name=t)


def checks(s):
    with s.setup():
        s.sign_in("ada", "adapassword")
        doc(s, "5 ")
        s.need(text(s).startswith("5"), "typing reaches the page", text(s))

    # The mouse.
    open_menu(s)
    p = panel(s)
    check("the menu opens the panel, the search box has the keyboard", p.get("open") and p.get("keyboard") is True and p.get("query") == "", p)
    if not p.get("open"):
        return
    c, r = s.snapshot("caret"), p["rect"]
    check("beside the text, not over the cursor", not (r[0] < c["x"] < r[2] and r[1] < c["y"] + c["h"] and c["y"] < r[3]), (c, r))
    pick(s, "±", settle=0.0)
    typ(" 2")
    check("click a character and type on in the document", text(s) == "5 ± 2" and panel(s)["open"] and panel(s)["query"] == "", (text(s), panel(s)))
    pick(s, "°"); pick(s, "×")
    check("two more", text(s) == "5 ± 2°×", text(s))
    s.key("ctrl+z")
    check("one Undo takes back one character", text(s) == "5 ± 2°", text(s))
    s.key("ctrl+z")
    check("and one more", text(s) == "5 ± 2", text(s))
    s.key("ctrl+y")
    check("Redo", text(s) == "5 ± 2°", text(s))
    s.key("ctrl+a", settle=0.3)
    pick(s, "≠") if tile(s, "≠") else pick(s, "•")
    check("the selection is replaced", len(text(s)) == 1 and text(s) in "≠•", text(s))
    s.key("Escape")
    check("Esc in the page closes the panel", panel(s)["open"] is False, panel(s))

    # Only the keyboard.
    doc(s, "ab")
    s.key("Left", settle=0.3)
    s.key("alt+slash", settle=0.8)
    typ("special char", 1.0)
    s.key("Return", settle=1.0)
    p = panel(s)
    check("opened with the keyboard alone", p.get("open") and p.get("keyboard") is True, p)
    typ("degree")
    check("letters go in the search", panel(s)["query"] == "degree" and panel(s)["marked"] == "°", panel(s))
    s.shot(f"search-{s.br}")
    subprocess.run(["xdotool", "keydown", "Return"], check=True); time.sleep(1.4)
    subprocess.run(["xdotool", "keyup", "Return"], check=True); time.sleep(0.6)
    check("a held Enter puts one in and closes", text(s) == "a°b" and panel(s)["open"] is False, (text(s), panel(s)))
    typ("x")
    check("typing goes on in the page", text(s) == "a°xb", text(s))
    open_menu(s)
    typ("chi", 0.0); s.key("shift+Return")
    typ("not equal"); s.key("shift+Return")
    check("Shift+Enter stays for the next search", text(s) == "a°xχ≠b" and panel(s)["open"] and panel(s)["keyboard"], (text(s), panel(s)))
    s.key("ctrl+z")
    check("Undo from the box takes the last one back", text(s) == "a°xχb" and panel(s)["query"] == "not equal", (text(s), panel(s)))
    typ("e"); s.key("Down"); s.key("Right"); s.key("Right")
    third = (panel(s).get("tiles") or [{}] * 3)[2].get("text")
    check("the arrows walk through the finds", panel(s)["marked"] == third, (panel(s)["marked"], third))
    s.key("Return")
    check("Enter puts the marked one in", text(s) == f"a°xχ{third}b" and not panel(s)["open"], text(s))
    open_menu(s)
    typ("qqqq"); s.key("Return")
    check("no result: Enter puts nothing in", text(s) == f"a°xχ{third}b" and panel(s)["open"], text(s))
    s.key("Escape", settle=0.4)
    check("Esc empties the search", panel(s)["open"] and panel(s)["query"] == "", panel(s))
    typ("U+2192"); check("a code", panel(s)["marked"] == "→", panel(s))
    s.key("Escape", settle=0.3); s.key("Escape")
    check("Esc again closes", panel(s)["open"] is False and "→" not in text(s), panel(s))

    # The keys the list names for the characters one can't see.
    before = text(s)
    s.key("ctrl+shift+space", settle=0.6)
    check("Ctrl+Shift+Space is a no-break space", "\u00a0" in text(s), repr(text(s)))

    # A real click elsewhere in the text, then the panel again.
    doc(s, "first")
    s.key("Return"); typ("second")
    c2 = s.snapshot("caret")
    open_menu(s)
    s.key("Escape")
    s.hook("caret.docStart"); time.sleep(0.4)
    c1 = s.snapshot("caret")
    open_menu(s)
    # The browser's own mouse, 2 px into the first letter: xdotool's click arrives 3 px too far right in Chromium
    # (the window's border), and 1 px left of the line is the margin, where a click selects the line.
    s.pg.mouse.click(c1["x"] + 2, c1["y"] + c1["h"] / 2); time.sleep(0.8)
    pick(s, "–")
    check("after a click in the text it goes in there", text(s).splitlines()[0].lower() == "–first", text(s))

    # Another text box has the keyboard: the character goes in there and the document stays as it is.
    doc(s, "one two three")
    body = text(s)
    comment = lambda: (s.hook("review.comments") or [{}])[0].get("text")
    open_menu(s); s.key("Escape")
    s.key("ctrl+Left", settle=0.2); s.key("ctrl+Left", settle=0.2); s.key("ctrl+shift+Right", settle=0.3)
    s.key("ctrl+alt+m", settle=1.0)
    typ("note")
    open_menu(s)
    pick(s, "±", settle=0.0)
    typ(" ok", 1.0)
    check("a click while a comment is typed goes into the comment", comment() == "note± ok" and text(s) == body, (s.hook("review.comments"), text(s)))
    r = panel(s)["rect"]
    s.click_xy(r[0] + 200, r[1] + 66, name="the search box")
    typ("degree"); s.key("Return"); typ("z", 1.0)
    check("and with Enter", comment() == "note± ok°z" and text(s) == body, (s.hook("review.comments"), text(s)))
    s.shot(f"comment-{s.br}")
    s.key("Escape"); s.key("Escape")

    doc(s, "one two three")
    body = text(s)
    query = lambda: (s.snapshot("shell.find") or {}).get("query")
    open_menu(s); s.key("Escape")
    s.key("ctrl+f", settle=1.0)
    typ("two"); s.key("Return", settle=0.6)
    open_menu(s)
    size = s.snapshot("shell.toolbar.size")
    s.key("ctrl+shift+period", settle=0.4); s.key("ctrl+z", settle=0.4)
    check("the text's keys and Undo do nothing from the fresh search box", s.snapshot("shell.toolbar.size") == size and text(s) == body, (size, s.snapshot("shell.toolbar.size"), text(s)))
    pick(s, "±", settle=0.0)
    typ("x", 1.0)
    check("a click while Find is typed in goes into Find", query() == "two±x" and text(s) == body, (query(), text(s)))
    r = panel(s)["rect"]
    s.click_xy(r[0] + 200, r[1] + 66, name="the search box")
    typ("degree"); s.key("Return"); typ("y", 1.0)
    check("and with Enter in Find", query() == "two±x°y" and text(s) == body, (query(), text(s)))
    s.shot(f"find-{s.br}")

    # The name in the header.
    doc(s, "one")
    body = text(s)
    open_menu(s)
    s.click_xy(640, 600, name="the page")
    s.click_text("menu:File"); time.sleep(0.6); s.click_text("Rename"); time.sleep(0.8)
    typ("Plan")
    pick(s, "±")
    typ("1")
    check("a click while the name is typed goes into the name", s.snapshot("shell.renaming") == "Plan±1" and text(s) == body, (s.snapshot("shell.renaming"), text(s)))
    s.key("Return")

    # Drag by its top row.
    doc(s, "first")
    open_menu(s)
    s.click_xy(640, 600, name="the page"); s.key("ctrl+Home", settle=0.3)
    pick(s, "–")
    r = panel(s)["rect"]
    s.pg.mouse.move(r[0] + 200, r[1] + 20); s.pg.mouse.down(); s.pg.mouse.move(r[0] + 100, r[1] + 60, steps=6); s.pg.mouse.up(); time.sleep(0.5)
    n = panel(s)["rect"]
    check("dragged by the top row", abs(n[0] - r[0] + 100) < 3, (r, n))
    typ("z")
    check("and typing still goes in the page", text(s).splitlines()[0].lower() == "–zfirst", text(s))

    # Kept on the account.
    s.wait_for(lambda: s.snapshot("shell.saved") == "saved", 30)
    time.sleep(3)
    doc(s)
    s.wait_for(lambda: "–" in (panel(s).get("recent") or []), 15)
    check("after a reload the recent ones are there, newest first", (panel(s).get("recent") or [])[:1] == ["–"], panel(s).get("recent"))

    # Somebody who may only read or comment.
    doc(s, "shared text")
    s.wait_for(lambda: s.snapshot("shell.saved") == "saved", 30)
    import urllib.parse
    fid = urllib.parse.parse_qs(urllib.parse.urlparse(s.pg.url).query)["file"][0]
    for right in ("view", "comment"):
        s.sign_in("ada", "adapassword")
        q = s.ctx.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": right}, "link": "none"}), headers={"content-type": "application/json"})
        check(f"shared with bob to {right}", q.status == 200, q.status)
        s.sign_in("bob", "bobspassword")
        s.open("docs", path=f"/docs/?file={fid}&test")
        s.wait_for(lambda: "shared" in text(s).lower(), 30)
        s.click_text("menu:Insert"); time.sleep(0.6); s.click_text("Special characters"); time.sleep(0.8)
        check(f"{right} only: it can't be opened", panel(s).get("open") is False and text(s).lower() == "shared text", panel(s))
        s.key("Escape")


def shots(s, theme):
    with s.setup():
        s.sign_in("ada", "adapassword")
    for w, h in ((1440, 900), (1200, 700)):
        s.pg.set_viewport_size({"width": w, "height": h})
        doc(s, "The groups differed, F(2, 57) = 4.18, p = .020, and the effect was large (")
        open_menu(s); time.sleep(1.5)
        s.shot(f"{theme}-{w}-open")
        if w == 1440:
            typ("arrow", 1.5); s.shot(f"{theme}-{w}-search")
            s.key("ctrl+a", settle=0.2); typ("qqqq", 1.0); s.shot(f"{theme}-{w}-nothing")
            s.key("Escape")
            r = panel(s)["rect"]
            s.pg.mouse.move(r[0] + 200, r[1] + 300)
            for n in range(12):
                s.pg.mouse.wheel(0, 60); time.sleep(0.1)
            time.sleep(1.5); s.shot(f"{theme}-{w}-scrolled")
            s.pg.mouse.move(r[0] + 200, r[1] + 110); time.sleep(1.2); s.shot(f"{theme}-{w}-tab-name")
        else:
            for n in range(9):
                s.key("Return", settle=0.1)
            typ("here", 1.0); s.shot(f"{theme}-{w}-lower")
    print("SHOTS", theme, flush=True)


OUT = dict(outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"))
if MODE == "pics":
    for theme in ("light", "dark"):
        with Session(None, theme=theme, **OUT) as s:
            shots(s, theme)
else:
    with Session(None, **OUT) as s:
        checks(s)
    print(f"{seen - len(fails)} of {seen} passed", flush=True)
    sys.exit(1 if fails else 0)
