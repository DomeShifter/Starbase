"""Card 625: Insert > Emoji in Docs with a real keyboard and mouse. Own test server only.
S625_MODE=checks (default): one browser. S625_MODE=pics: pictures, light and dark, at 1200 and 1440. S625_MODE=scroll: how long the frames take."""
import copy, io, json, os, re, subprocess, sys, time, urllib.parse, zipfile
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
MODE = os.environ.get("S625_MODE") or (sys.argv[1] if len(sys.argv) > 1 else "checks")
fails, seen, asked = [], 0, []
# Height of the panel's top row; below it the search box (36), then the tabs or the skins.
TOP = 56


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


def open_menu(s, row="Emoji"):
    s.click_text("menu:Insert"); time.sleep(0.6)
    s.click_text(row)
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


def one(s):
    """The first find, once the panel has made its list."""
    time.sleep(0.4)
    return panel(s).get("marked")


def saved(s):
    """The document's number, and its text part as the server has it."""
    s.wait_for(lambda: s.snapshot("shell.saved") == "saved", 30); time.sleep(3)
    fid = urllib.parse.parse_qs(urllib.parse.urlparse(s.pg.url).query)["file"][0]
    raw = s.ctx.request.get(s.base + f"/api/files/{fid}").body()
    try:
        return fid, zipfile.ZipFile(io.BytesIO(raw)).read("word/document.xml").decode()
    except Exception as e:
        return fid, f"{e} {raw[:60]}"


def word_text(s, fid):
    raw = s.ctx.request.get(s.base + f"/api/files/{fid}").body()
    return "".join(re.findall(r"<w:t[^>]*>([^<]*)", zipfile.ZipFile(io.BytesIO(raw)).read("word/document.xml").decode()))


def long_file():
    """300 pages of plain text."""
    ct, rel = "application/vnd.openxmlformats", "http://schemas.openxmlformats.org"
    line = "The quick brown fox jumps over the lazy dog. " * 6
    brk = '<w:r><w:br w:type="page"/></w:r>'
    body = "".join(f'<w:p>{brk if i and i % 10 == 0 else ""}<w:r><w:t>{i} {line}</w:t></w:r></w:p>' for i in range(3000))
    parts = {
        "[Content_Types].xml": f'<Types xmlns="{rel}/package/2006/content-types"><Default Extension="rels" ContentType="{ct}-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{ct}-officedocument.wordprocessingml.document.main+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="{rel}/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'<w:document xmlns:w="{rel}/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for n, t in parts.items():
            z.writestr(n, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + t)
    return out.getvalue()


def more(s):
    """A selected word, Shift+Enter, Suggesting, and a long document."""
    doc(s, "Good word")
    s.key("ctrl+shift+Left")
    open_menu(s); typ("party popper"); one(s); s.key("shift+Return")
    p = panel(s)
    check("Shift+Enter replaces the selected word, the panel and its box stay", text(s) == "Good 🎉" and p["open"] and p["keyboard"] is True, (text(s), p.get("query")))
    typ("rocket"); one(s); s.key("Return")
    check("the next word typed was a new search", text(s) == "Good 🎉🚀" and not panel(s)["open"], text(s))
    s.key("ctrl+z"); s.key("ctrl+z")
    check("two Undos give the word back", text(s) == "Good word", text(s))

    doc(s, "Keep word"); saved(s)
    s.click_text("mode:dropdown"); time.sleep(0.6); s.click_text("mode:Suggesting"); time.sleep(0.8)
    check("Suggesting is on", s.snapshot("mode") == "suggesting" or s.snapshot("shell.mode") == "suggesting", s.snapshot("shell"))
    s.key("ctrl+shift+Left")
    open_menu(s); typ("rocket"); one(s); s.key("Return")
    xml = saved(s)[1]
    ins, gone = re.findall(r"<w:ins .*?</w:ins>", xml), re.findall(r"<w:del .*?</w:del>", xml)
    check("in Suggesting it is suggested, and the word struck out", any("🚀" in i for i in ins) and any("word" in d for d in gone), xml[-600:])

    r = s.ctx.request.post(s.base + f"/api/files?name={s.unique('c625-long')}.docx&folder=ada&as_is=1", data=long_file(), headers={"content-type": "application/octet-stream"})
    s.open("docs", path=f"/docs/?file={r.json()['id']}&test")
    s.need(s.wait_for(lambda: "The quick" in text(s) and s.snapshot("words")["words"] > 150_000, 90), "300 pages are open", s.snapshot("words"))
    s.click_xy(640, 600, name="the page"); s.key("ctrl+End", settle=2)
    # The page's text is too long to be read whole: the end of the last line is read by selecting it.
    line = lambda: (s.key("shift+Home", settle=0.4), s.snapshot("selectedText") or "", s.key("Right", settle=0.2))[1]
    check("300 pages: the cursor is at the end", line().endswith("dog. "), line()[-40:])
    # A line of its own: beside an emoji a full line may break.
    s.key("Return", settle=0.3); typ("Last ")
    open_menu(s); typ("party popper"); one(s)
    s.shot(f"long-{s.br}")
    t = time.time(); s.key("Return", settle=0)
    s.wait_for(lambda: not panel(s)["open"], 10, 0.02)
    print(f"  LONG the panel is closed and the page drawn after {time.time() - t:.2f} s", flush=True)
    typ("ab")
    check("300 pages: it goes in at the end, and typing goes on", line() == "Last 🎉ab", line()[-40:])
    s.key("ctrl+z"); s.key("ctrl+z")
    check("300 pages: Undo takes it back", line().rstrip() == "Last", line()[-40:])


def place(s, t):
    at = tile(s, t)
    return at and (round(at[0], 1), round(at[1], 1))


def tabs(s):
    """Tab goes between the search and the list; Escape gives the page its keyboard back from everywhere."""
    for half in ("Emoji", "Special characters"):
        doc(s, "Hi")
        for n in range(6):
            open_menu(s, half)
            kept = []
            for _ in range(n):
                s.key("Tab", settle=0.3); kept.append(panel(s).get("keyboard"))
            s.key("Escape", settle=0.4); closed = panel(s).get("open") is False
            typ(str(n), 0.4)
            check(f"{half}: Tab {n} times, Escape, and the next letter is in the text",
                  all(k is True for k in kept) and closed and text(s) == "Hi" + "".join(map(str, range(n + 1))), (kept, closed, text(s)))
    open_menu(s); s.key("Tab", settle=0.3)
    first = panel(s).get("marked")
    s.key("Right", settle=0.3); second = panel(s).get("marked"); s.key("Tab", settle=0.3); back = panel(s).get("marked")
    check("Tab marks the first of the list, the arrows walk on, Tab goes back", first and second and first != second and back is None, (first, second, back))
    typ("uk"); one(s); s.key("Tab", settle=0.3); s.key("Return")
    check("Tab after a search, then Enter, picks the find", text(s).endswith("🇬🇧"), text(s))


def toned(s):
    """Emoji in a skin tone, code by code, in the saved file. The tone is Medium light since the checks above."""
    doc(s, "a")
    check("the tone is still Medium light", panel(s).get("tone") == 2, panel(s).get("tone"))
    want = "a"
    for name, codes in (("thumbs up", [0x1F44D, 0x1F3FC]), ("victory hand", [0x270C, 0x1F3FC]),
                        ("people holding hands", [0x1F9D1, 0x1F3FC, 0x200D, 0x1F91D, 0x200D, 0x1F9D1, 0x1F3FC]), ("party popper", [0x1F389])):
        open_menu(s); typ(name); one(s); s.key("Return")
        want += "".join(map(chr, codes))
    s.shot(f"toned-{s.br}")
    codes = lambda t: [f"{ord(c):X}" for c in t]
    check("the text has them code by code", codes(text(s)) == codes(want), codes(text(s)))
    fid, xml = saved(s)
    got = word_text(s, fid)
    check("and the saved file too", codes(got) == codes(want), codes(got))


def retry(s):
    """The font fails, is fetched again by itself, fails once more and then comes: no emoji moves on the screen."""
    held, seen_urls = [], []

    def answer(route):
        seen_urls.append(1)
        route.abort() if len(seen_urls) == 1 else held.append(route)

    s.ctx.route("**/NotoColorEmoji*", answer)
    try:
        doc(s, "a")
        open_menu(s, "Special characters")
        check("Special characters alone ask for no emoji font", not seen_urls and panel(s).get("font") == "Coming", (seen_urls, panel(s).get("font")))
        typ("star")
        check("a search there that finds emoji does, and a refusal is said", s.wait_for(lambda: panel(s).get("font") == "Missing", 20), panel(s).get("font"))
        time.sleep(0.4); s.shot(f"characters-missing-{s.br}")
        at = {"Missing": place(s, "⭐")}
        for state, act in (("Again", None), ("Missing again", "abort"), ("Again twice", None), ("Here", "continue_")):
            if act:
                getattr(held.pop(), act)()
            s.need(s.wait_for(lambda: panel(s).get("font") == state.split()[0] and (act or held), 30, 0.1), f"the font is: {state}", panel(s).get("font"))
            time.sleep(0.4); at[state] = place(s, "⭐")
            if state == "Again":
                s.shot(f"characters-again-{s.br}")
        check("no emoji moved before, during and after the tries", at["Missing"] and len(set(at.values())) == 1, at)
        s.shot(f"characters-come-{s.br}")
    finally:
        s.ctx.unroute("**/NotoColorEmoji*")


def checks(s):
    s.pg.on("request", lambda r: asked.append(r.url) if "NotoColorEmoji" in r.url else None)
    with s.setup():
        s.sign_in("ada", "adapassword")
        doc(s, "Hi ")
        s.need(text(s).startswith("Hi"), "typing reaches the page", text(s))
    check("a text without emoji asks for no emoji font", not asked, asked)
    open_menu(s, "Special characters"); time.sleep(0.5)
    check("nor do the special characters by themselves", not asked, asked)
    typ("star")
    check("a search in Special characters that finds emoji fetches it", s.wait_for(lambda: panel(s).get("font") == "Here", 20) and len(asked) == 1, (panel(s).get("font"), asked))
    s.wait_for(lambda: panel(s).get("waiting") is False, 20); time.sleep(0.5)
    check("both halves' stars are there", tile(s, "★") and tile(s, "⭐"), panel(s).get("tiles"))
    s.shot(f"characters-star-{s.br}")
    s.key("Escape", settle=0.3); s.key("Escape", settle=0.3)
    asked.clear(); doc(s, "Hi ")

    open_menu(s)
    p = panel(s)
    check("the menu opens the emoji half, the search box has the keyboard", p.get("open") and p.get("keyboard") is True and p.get("half") == "Emoji", p)
    if p.get("half") != "Emoji":
        return
    check("the font comes for the panel, once", s.wait_for(lambda: panel(s).get("font") == "Here", 20) and len(asked) == 1, (panel(s).get("font"), asked))
    c, r = s.snapshot("caret"), p["rect"]
    check("beside the text, not over the cursor", not (r[0] < c["x"] < r[2] and r[1] < c["y"] + c["h"] and c["y"] < r[3]), (c, r))
    typ("uk")
    check("uk finds the British flag first", one(s) == "🇬🇧", panel(s))
    s.shot(f"uk-{s.br}")
    pick(s, "🇬🇧", settle=0.0)
    typ(" and")
    check("click it and type on in the document", text(s) == "Hi 🇬🇧 and" and panel(s)["open"] and panel(s)["query"] == "uk", (text(s), panel(s).get("query")))
    s.key("ctrl+z")
    # On a busy machine the first reading can be older than the key: read until it is there, 5 s at most.
    check("Undo takes back the typing", s.wait_for(lambda: text(s).rstrip() == "Hi 🇬🇧", 5, 0.1), text(s))
    s.key("ctrl+z")
    check("and once more the emoji alone", text(s).rstrip() == "Hi", text(s))
    s.key("ctrl+y")
    check("Redo puts it back", text(s).rstrip() == "Hi 🇬🇧", text(s))

    # The skin tone, and one sign for the arrows and Backspace.
    r = panel(s)["rect"]
    s.click_xy(r[0] + 150, r[1] + TOP + 18, name="the search box")
    s.key("ctrl+a", settle=0.2); typ("thumbs up")
    hand = (r[2] - 16 - 18, r[1] + TOP + 18)
    s.click_xy(*hand, name="the hand"); s.shot(f"tones-{s.br}")
    # Six hands of 40 in a row that ends where the button ends; the third from the left is Medium light.
    s.click_xy(r[2] - 16 - 4 - 40 * 3 - 20, r[1] + TOP + 36 + 4 + 4 + 20, name="Medium light")
    check("the tone is chosen", panel(s).get("tone") == 2 and panel(s).get("keyboard") is True, panel(s).get("tone"))
    s.key("Return")
    check("Enter puts in a toned one and closes", text(s) == "Hi 🇬🇧👍🏼" and not panel(s)["open"], text(s))
    typ("x"); s.key("Left"); s.key("BackSpace")
    check("Backspace takes it whole", text(s) == "Hi 🇬🇧x", text(s))
    s.key("ctrl+z")
    check("and Undo brings it back whole", text(s) == "Hi 🇬🇧👍🏼x", text(s))

    # Both halves.
    open_menu(s)
    typ("star")
    tiles = [t["text"] for t in panel(s)["tiles"]]
    check("a search looks in both halves", one(s) == "⭐" and "★" in tiles, tiles)
    s.key("Escape", settle=0.4); check("Esc empties the search", panel(s)["open"] and panel(s)["query"] == "", panel(s).get("query"))
    s.click_xy(r[0] + 160, r[1] + TOP / 2 + 2, name="Special characters")
    if panel(s).get("half") != "Special characters":
        s.click_xy(panel(s)["rect"][0] + 160, panel(s)["rect"][1] + TOP / 2 + 2, name="Special characters")
    typ("degree")
    check("the switch, then the letters go into the search", panel(s)["half"] == "Special characters" and one(s) == "°" and "degree" not in text(s), panel(s))
    s.key("Escape", settle=0.3); s.key("Escape")
    check("Esc again closes", panel(s)["open"] is False, panel(s))
    open_menu(s, "Special characters")
    check("Insert > Special characters opens its own half", panel(s)["half"] == "Special characters", panel(s).get("half"))
    s.key("Escape")

    # Kept on the account, and in the saved file.
    want = text(s)
    fid, xml = saved(s)
    check("the saved file has the same letters and no emoji font", "🇬🇧👍🏼" in xml and "Emoji" not in xml, xml[-500:])
    s.open("docs", path=f"/docs/?file={fid}&test")
    s.wait_for(lambda: text(s) == want, 30)
    s.wait_for(lambda: (panel(s).get("recentEmoji") or []), 15)
    p = panel(s)
    check("after a reload Recent and the tone are there", p.get("recentEmoji", [])[:2] == ["👍", "🇬🇧"] and p.get("tone") == 2, p)
    open_menu(s); time.sleep(1)
    check("Recent is the first row", [t["text"] for t in panel(s)["tiles"]][:2] == ["👍", "🇬🇧"], panel(s)["tiles"][:3])
    s.key("Escape")

    # Two people. Docs has no live typing together: who saves second gets a "(conflicted copy)". A pick made after
    # the other one's save must be in it, and the panel must not put it in anywhere else.
    q = s.ctx.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": "edit"}, "link": "none"}), headers={"content-type": "application/json"})
    check("shared with bob", q.status == 200, q.status)
    b = copy.copy(s)
    b.ctx = s.b.new_context(viewport={"width": 1280, "height": 800})
    try:
        s.click_xy(*(lambda c: (c["x"], c["y"] + c["h"] / 2))(s.snapshot("caret")), name="the text"); s.key("End")
        open_menu(s)
        b.pg = b.ctx.new_page()
        b.sign_in("bob", "bobspassword")
        b.open("docs", path=f"/docs/?file={fid}&test")
        b.wait_for(lambda: text(b) == want, 30)
        # Two windows: from here on each page gets its keys itself, whichever window is in front.
        c = b.snapshot("caret")
        b.pg.mouse.click(c["x"] + 60, c["y"] + c["h"] / 2); time.sleep(0.5)
        for k in ("Home", "Enter", "ArrowUp"):
            b.pg.keyboard.press(k); time.sleep(0.3)
        b.pg.keyboard.type("Bob above", delay=60)
        check("bob writes above and it is saved", b.wait_for(lambda: "Bob above" in saved(b)[1], 30), text(b))
        s.pg.bring_to_front()
        s.pg.keyboard.type("party popper", delay=60); one(s); s.pg.keyboard.press("Enter"); time.sleep(1)
        mine = text(s)
        check("the pick goes in at my own cursor", mine.rstrip() == want.rstrip() + "🎉", mine)
        told = s.wait_for(lambda: "conflicted copy" in json.dumps([s.snapshot("bar"), s.snapshot("shell.notice")]), 60)
        check("I am told of the copy", told, (s.snapshot("bar"), s.snapshot("shell.notice")))
        every = [(f["name"], f["id"]) for f in s.ctx.request.get(s.base + "/api/files").json()["files"]]
        copies = [word_text(s, i) for n, i in every if "conflicted" in n]
        check("my pick is in the copy", any("🇬🇧👍🏼x🎉" in x for x in copies), (every[-3:], copies))
        check("and bob's words are in the file", "Bob above" in word_text(s, fid), word_text(s, fid))
    finally:
        b.ctx.close()

    more(s)
    tabs(s)
    toned(s)
    retry(s)

    # The font can't be had.
    s.ctx.route("**/NotoColorEmoji*", lambda route: route.abort())
    doc(s, "a")
    open_menu(s)
    check("without the font the panel says so", s.wait_for(lambda: panel(s).get("font") == "Missing", 20), panel(s).get("font"))
    time.sleep(0.5); s.shot(f"missing-{s.br}")
    typ("tea"); s.key("Return")
    check("and a pick still works", text(s) == "a☕", text(s))
    s.ctx.unroute("**/NotoColorEmoji*")

    # Who may only read or comment.
    for right in ("view", "comment"):
        s.sign_in("ada", "adapassword")
        s.ctx.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": right}, "link": "none"}), headers={"content-type": "application/json"})
        s.sign_in("bob", "bobspassword")
        s.open("docs", path=f"/docs/?file={fid}&test")
        s.wait_for(lambda: "Bob above" in text(s), 30)
        want = text(s)
        s.click_text("menu:Insert"); time.sleep(0.6); s.click_text("Emoji"); time.sleep(0.8)
        check(f"{right} only: it can't be opened", panel(s).get("open") is False and text(s) == want, panel(s).get("open"))
        s.key("Escape")


FRAMES = """(() => { window.__f = []; let last = performance.now();
 const go = () => { const n = performance.now(); window.__f.push(n - last); last = n; requestAnimationFrame(go); }; requestAnimationFrame(go);
 window.__long = []; const r = window.requestAnimationFrame.bind(window);
 window.requestAnimationFrame = f => r(t => { const a = performance.now(); f(t); window.__long.push(performance.now() - a); }); })()"""


def scroll(s):
    """How long the page's own work takes per frame: opening, and scrolling through everything once."""
    s.ctx.add_init_script(FRAMES)
    with s.setup():
        s.sign_in("ada", "adapassword")
        doc(s, "Hi ")
    open_menu(s); s.wait_for(lambda: panel(s).get("font") == "Here", 20)
    s.wait_for(lambda: panel(s).get("waiting") is False, 20); s.key("Escape")
    # Again with the font there: nothing is drawn yet after a reload of the page only, so this is the second opening.
    r = None
    s.pg.evaluate("window.__long = []"); t = time.time()
    open_menu(s); s.wait_for(lambda: panel(s).get("waiting") is False, 20, 0.02)
    show("open again", s.pg.evaluate("window.__long"), t)
    r = panel(s)["rect"]
    s.pg.mouse.move(r[0] + 200, r[1] + 300); time.sleep(0.5)
    s.pg.evaluate("window.__long = []"); t = time.time()
    for n in range(150):
        s.pg.mouse.wheel(0, 60); time.sleep(0.03)
    s.wait_for(lambda: panel(s).get("waiting") is False, 20, 0.05)
    show("scrolling through all", s.pg.evaluate("window.__long"), t)


def show(what, ms, t):
    ms = sorted(ms) or [0]
    over = sum(1 for m in ms if m > 33)
    print(f"  FRAMES {what}: {len(ms)} frames in {time.time() - t:.1f} s, middle {ms[len(ms) // 2]:.1f} ms, 95% {ms[int(len(ms) * .95)]:.1f}, worst {[round(m) for m in ms[-6:]]}, over 33 ms: {over}", flush=True)


def shots(s, theme):
    with s.setup():
        s.sign_in("ada", "adapassword")
    for w, h in ((1440, 900), (1200, 700)):
        s.pg.set_viewport_size({"width": w, "height": h})
        doc(s, "Thanks everyone, see you on Friday ")
        open_menu(s); s.wait_for(lambda: panel(s).get("font") == "Here", 20); time.sleep(2)
        r = panel(s)["rect"]
        s.pg.mouse.move(r[0] + 16 + 4 * 40 + 20, r[1] + TOP + 36 + 8 + 36 + 28 * 2 + 40 * 4 + 20); time.sleep(0.6)
        s.shot(f"{theme}-{w}-{s.br}-open")
        if w == 1440:
            s.click_xy(r[2] - 34, r[1] + TOP + 18, name="the hand"); time.sleep(0.8); s.shot(f"{theme}-{w}-{s.br}-tones"); s.key("Escape")
            typ("star", 1.5); s.shot(f"{theme}-{w}-{s.br}-search")
            s.key("ctrl+a", settle=0.2); typ("uk", 1.2); s.shot(f"{theme}-{w}-{s.br}-uk"); s.key("Escape")
            s.click_xy(r[2] - 36, r[1] + TOP + 36 + 8 + 18, name="Flags"); time.sleep(1.5); s.shot(f"{theme}-{w}-{s.br}-flags")
            s.click_xy(r[0] + 160, r[1] + TOP / 2 + 2, name="Special characters"); time.sleep(1.2); s.shot(f"{theme}-{w}-{s.br}-characters")
    print("SHOTS", theme, flush=True)


OUT = dict(outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"))
if MODE in ("pics", "scroll"):
    for theme in ("light", "dark") if MODE == "pics" else ("light",):
        with Session(None, theme=theme, **OUT) as s:
            shots(s, theme) if MODE == "pics" else scroll(s)
else:
    with Session(None, **OUT) as s:
        checks(s)
    print(f"{seen - len(fails)} of {seen} passed", flush=True)
    sys.exit(1 if fails else 0)
