#!/usr/bin/env python3
"""Card 645, real input: Link in Docs. Judged by the file the server has (where a link goes, on which words) and by
the text on the page, so that it also runs against a build with WordCraft's own window, where 1, 2 and 5 must fail.
 1  words selected, Ctrl+K, example.com, Enter: a link to https://example.com, the words as they were
 2  the caret in that link, Ctrl+K: its address is there, and Save changes nothing
 3  Remove link: the words stay; one Undo brings the link back
 4  a heading chosen, Insert clicked twice: one link, and following it goes there
 5  a heading is put in above while the window is open: the link goes to the chosen one
 6  words are put in front of the selected ones while the window is open: the link is on the same words
 7  Ctrl+K and typing at once, Escape and typing at once: each letter once, where it belongs
 8  a click outside leaves the window and the typed address
 9  Page setup and Borders: Enter, a click outside and Escape do what they did
Docs has no live co-editing (a second person's save becomes a "(conflicted copy)", card 495), so the changes of 5 and 6
come through the page's command API, as an agent's do.
Args: BASE_URL --browser chromium|firefox [--shots DIR] [--only 1,5]. Needs starbase_ui.py (~/.claude/tools)."""
import html, io, json, os, re, sys, time, traceback, zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c645-link", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http")).rstrip("/")
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
only = args[args.index("--only") + 1].split(",") if "--only" in args else None
fails, ran = [], 0
J = {"content-type": "application/json"}
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PARAS = [("Heading1", "Plan"), ("", "The *shared garden* shed has a key."), ("Heading1", "Costs"), ("", "Soil and pots."),
         ("Heading2", "Tools"), ("", "A spade."), ("Heading1", "Summer"), ("", "Open on Sundays.")]
WORDS = (4, 17)  # "shared garden" in paragraph 1


def check(name, ok, detail=""):
    global ran
    ran += 1
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        fails.append(name)


def word_file():
    def para(style, text):
        runs = "".join(f'<w:r>{"<w:rPr><w:b/></w:rPr>" if i % 2 else ""}<w:t xml:space="preserve">{t}</w:t></w:r>' for i, t in enumerate(text.split("*")) if t)
        return f'<w:p>{f"<w:pPr><w:pStyle w:val={chr(34)}{style}{chr(34)}/></w:pPr>" if style else ""}{runs}</w:p>'
    head = lambda n: f'<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:pPr><w:outlineLvl w:val="{n - 1}"/></w:pPr><w:rPr><w:sz w:val="{36 - 4 * n}"/></w:rPr></w:style>'  # noqa: E731
    ct = "application/vnd.openxmlformats-officedocument.wordprocessingml"
    parts = {
        "[Content_Types].xml": f'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{ct}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{ct}.styles+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="word/document.xml"/></Relationships>',
        "word/_rels/document.xml.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE}/styles" Target="styles.xml"/></Relationships>',
        "word/styles.xml": f'<w:styles {W}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{head(1)}{head(2)}</w:styles>',
        "word/document.xml": f'<w:document {W}><w:body>{"".join(para(*p) for p in PARAS)}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in parts.items():
            z.writestr(name, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + text)
    return out.getvalue()


def words(xml): return html.unescape("".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", xml)))


class Doc:
    """A new copy of the document in ada's page."""

    def __init__(self, s, case):
        self.s, self.k = s, s.pg.keyboard
        self.api = s.pw.request.new_context()
        a = self.api.post(base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
        s.need(a.status == 200, "ada signed in", a.status)
        r = self.api.post(f"{base}/api/files?folder=ada&name={s.unique('c645-' + case)}.docx", data=word_file())
        s.need(r.status == 201, "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        s.open("docs", path=f"/docs/?file={self.fid}&test")
        s.need(s.wait_for(lambda: "Open on Sundays" in self.text(), 40), "opened")
        s.pg.wait_for_timeout(1500)
        self.page = (self.shell().get("pageRects") or [[200, 150, 800, 400]])[0]
        s.click_xy(self.page[0] + self.page[2] / 2, self.page[1] + 40)

    def shell(self): return self.s.snapshot("shell") or {}
    def text(self): return self.s.snapshot("text") or ""
    def link(self): return self.shell().get("link") or {}
    def targets(self): return self.s.snapshot("targets") or {}
    def lines(self): return self.text().replace("\r", "").split("\n")

    def select(self, block, a, b):
        self.s.hook("select.range", anchor={"block": block, "off": a}, focus={"block": block, "off": b})
        self.s.pg.wait_for_timeout(400)

    def open(self):
        """Ctrl+K; whether our window came (a build without it shows WordCraft's)."""
        self.k.press("Control+k")
        self.s.pg.wait_for_timeout(1200)
        return bool(self.link().get("open"))

    def type(self, t):
        self.k.type(t, delay=25)
        self.s.pg.wait_for_timeout(500)

    def press(self, name):
        self.s.click_text(name)
        self.s.pg.wait_for_timeout(700)

    def row(self, words):
        """The place named so in the list."""
        return next((t for t in self.targets() if t.startswith("link:place:") and t.endswith(":" + words)), f"link:place:?:{words}")

    def middle(self, name):
        return self.targets()[name][:2]

    def saved(self, untouched=False):
        """The file on the server once this page has nothing left to save. `untouched`: nothing was ever changed, so
        the page has no save to tell of, and any other state is a change that shouldn't be there."""
        want = "nothing" if untouched else "saved"
        self.s.need(self.s.wait_for(lambda: self.shell().get("saved") == want and not self.s.snapshot("dirty"), 40), "saved", self.shell().get("saved"))
        r = self.api.get(f"{base}/api/files/{self.fid}")
        self.s.need(r.status == 200, "the file", r.status)
        z = zipfile.ZipFile(io.BytesIO(r.body()))
        rels = dict(re.findall(r'<Relationship Id="([^"]+)"[^>]*? Target="([^"]*)"', z.read("word/_rels/document.xml.rels").decode()))
        rels |= {i: t for t, i in re.findall(r'<Relationship [^>]*?Target="([^"]*)"[^>]*? Id="([^"]+)"', z.read("word/_rels/document.xml.rels").decode())}
        xml = z.read("word/document.xml").decode()
        paras = re.findall(r"<w:p[ >].*?</w:p>", xml, re.S)
        links = []
        for at, body in re.findall(r"<w:hyperlink ([^>]*)>(.*?)</w:hyperlink>", xml, re.S):
            rid, anchor = re.search(r'r:id="([^"]+)"', at), re.search(r'w:anchor="([^"]+)"', at)
            goes = html.unescape(rels.get(rid[1], "?")) if rid else None
            if anchor:
                goes = next((i for i, p in enumerate(paras) if f'w:name="{anchor[1]}"' in p), "no such bookmark")
                goes = (goes, words(paras[goes])) if isinstance(goes, int) else goes
            links.append((goes, words(body)))
        return links, [words(p) for p in paras], xml


OLD = {"place": (725, 256), "last": (440, 495), "ok": (775, 558)}


def old_heading(d):
    """The last heading, Summer, in WordCraft's own window, which has no names for its controls: by where it draws them."""
    d.s.shot("old-window")
    d.s.pg.mouse.click(*OLD["place"])
    d.s.pg.wait_for_timeout(700)
    d.s.pg.mouse.move(600, 450)
    d.s.pg.mouse.wheel(0, 900)
    d.s.pg.wait_for_timeout(700)
    d.s.shot("old-places")
    d.s.pg.mouse.click(*OLD["last"])
    d.s.pg.wait_for_timeout(500)


def one(d, then=()):
    d.select(1, *WORDS)
    ours = d.open()
    d.s.shot("1-new-link")
    d.type("example.com")
    d.k.press("Enter")
    d.s.pg.wait_for_timeout(800)
    links, paras, xml = d.saved()
    check("1 the link goes to https://example.com", [g for g, _ in links] in (["https://example.com"], ["https://example.com/"]), links)
    check("1 it is on the chosen words, the text is as it was", [w for _, w in links] == ["shared garden"] and paras == [t.replace("*", "") for _, t in PARAS], (links, paras))
    check("1 the bold words are still bold", re.search(r"<w:b/>.*?shared garden", xml, re.S) is not None)
    d.select(1, 9, 9)
    d.open()
    d.s.shot("2-edit-link")
    w = d.link()
    check("2 the window says Edit link, with the address and the words", (w.get("title"), w.get("address"), w.get("text")) == ("Edit link", "https://example.com", "shared garden"), w)
    if not ours:
        d.k.press("Escape")
        check("3 Remove link", False, "no such button")
        return
    d.press("link:save")
    check("2 Save closes it", not d.link().get("open"), d.link())
    check("2 nothing changed", d.saved()[2] == xml)
    d.select(1, 9, 9)
    d.open()
    d.press("link:remove")
    links, paras, _ = d.saved()
    check("3 the link is gone, the words stay", links == [] and paras[1] == "The shared garden shed has a key.", (links, paras[1]))
    d.k.press("Control+z")
    d.s.pg.wait_for_timeout(700)
    check("3 one Undo brings it back", [w for _, w in d.saved()[0]] == ["shared garden"], d.saved()[0])


def four(d):
    d.select(1, *WORDS)
    if not d.open():
        old_heading(d)
        x, y = OLD["ok"]
    else:
        d.press(d.row("Summer"))
        d.s.shot("4-place")
        x, y = d.middle("link:save")
    d.s.pg.mouse.move(x, y)
    d.s.pg.mouse.dblclick(x, y)
    d.s.pg.wait_for_timeout(1000)
    links, paras, _ = d.saved()
    check("4 one link, to the chosen heading", links == [((6, "Summer"), "shared garden")], links)
    check("4 the text is as it was", paras == [t.replace("*", "") for _, t in PARAS], paras)
    d.select(1, 8, 8)
    c = d.s.snapshot("caret")
    d.k.down("Control")
    d.s.pg.mouse.move(c["x"] + 2, c["y"] + c["h"] / 2)
    d.s.pg.wait_for_timeout(300)
    d.s.pg.mouse.click(c["x"] + 2, c["y"] + c["h"] / 2)
    d.k.up("Control")
    d.s.pg.wait_for_timeout(700)
    d.type("Z")
    check("4 following it goes to the heading", "ZSummer" in d.text(), d.lines())


def five(d):
    d.select(1, *WORDS)
    ours = d.open()
    if ours:
        d.press(d.row("Summer"))
    else:
        old_heading(d)
    d.s.hook("select.range", anchor={"block": 2, "off": 0}, focus={"block": 2, "off": 0})
    d.s.hook("text.insert", text="New")
    d.s.hook("text.newParagraph")
    d.s.pg.wait_for_timeout(700)
    heads = [h["text"] for h in d.s.hook("link.targets")["headings"]]
    d.s.need(heads == ["Plan", "New", "Costs", "Tools", "Summer"], "a heading was put in above", heads)
    if ours:
        check("5 the window is still open, the place still chosen", (d.link().get("place") or {}).get("name") == "Summer" and d.link().get("ready") is True, d.link())
        d.press("link:save")
    else:
        d.s.pg.mouse.click(*OLD["ok"])
        d.s.pg.wait_for_timeout(700)
    links, paras, _ = d.saved()
    check("5 the link goes to the chosen heading", [g for g, _ in links] == [(7, "Summer")], links)
    check("5 it is on the chosen words", [w for _, w in links] == ["shared garden"], (links, paras))


def six(d):
    d.select(1, *WORDS)
    d.open()
    d.type("example.org/x")
    d.s.hook("select.range", anchor={"block": 1, "off": 0}, focus={"block": 1, "off": 0})
    d.s.hook("text.insert", text="Today: ")
    d.s.pg.wait_for_timeout(700)
    d.k.press("Enter")
    d.s.pg.wait_for_timeout(800)
    links, paras, _ = d.saved()
    check("6 the link is on the same words", [w for _, w in links] == ["shared garden"], links)
    check("6 the text put in stays, and nothing else came", paras[1] == "Today: The shared garden shed has a key.", paras[1])


def seven(d):
    d.select(1, *WORDS)
    before = d.text()
    d.k.press("Control+k")
    d.k.type("quick.example")
    d.s.pg.wait_for_timeout(1000)
    w = d.link()
    check("7 what is typed at once is all in the box", w.get("address") == "quick.example" and w.get("text") == "shared garden", w)
    check("7 none of it is on the page", d.text() == before, d.lines())
    d.k.press("Escape")
    d.k.type("now")
    d.s.pg.wait_for_timeout(1000)
    check("7 Escape closes it, what follows is on the page once", not d.link().get("open") and d.text() == before.replace("shared garden", "now"), d.lines())


def eight(d):
    d.select(1, *WORDS)
    d.open()
    d.type("example.net")
    d.s.pg.mouse.click(12, 580)
    d.s.pg.wait_for_timeout(800)
    w = d.link()
    check("8 a click outside: window and address are still there", w.get("open") is True and w.get("address") == "example.net", w)
    d.type("/a")
    check("8 and typing goes on in the box", d.link().get("address") == "example.net/a" and "/a" not in d.text(), d.link())
    d.k.press("Escape")
    d.s.pg.wait_for_timeout(600)
    links, paras, _ = d.saved(untouched=True)
    check("8 Escape closes it and changes nothing", not d.link().get("open") and links == [] and paras == [t.replace("*", "") for _, t in PARAS], (d.link(), links, paras))


def nine(d):
    is_open = lambda name: (d.shell().get("dialogs") or {}).get(name) is not None  # noqa: E731
    for name, menu, row in (("pageSetup", "menu:File", "Page setup"), ("borders", "menu:Format", "Borders and shading")):
        seen = []
        for do in (lambda: d.k.press("Enter"), lambda: d.s.pg.mouse.click(12, 580), lambda: d.k.press("Escape")):
            if not is_open(name):
                d.s.click_text(menu)
                if name == "borders" and row not in d.targets():
                    d.s.click_text("Paragraph styles")
                d.s.click_text(row)
                d.s.need(d.s.wait_for(lambda: is_open(name), 10), f"{name} is open")
            do()
            d.s.pg.wait_for_timeout(800)
            seen.append(is_open(name))
        print(f"  {name}: open after Enter, a click outside, Escape: {seen}", flush=True)
        check(f"9 {name}: Enter with nothing changed, a click outside, Escape", seen == [True, False, False], seen)
    check("9 the document is as it was", d.lines()[:2] == ["Plan", "The shared garden shed has a key."], d.lines())


with U.Session(br, base=base, outdir="shots", theme="light") as s:
    with s.setup():
        s.base = base  # plain http by the server's address, not localhost
        s.sign_in("ada")
        s.pg.set_viewport_size({"width": 1200, "height": 600})
    for n, fn in (("1", one), ("4", four), ("5", five), ("6", six), ("7", seven), ("8", eight), ("9", nine)):
        if only and n not in only:
            continue
        try:
            with s.setup():
                d = Doc(s, n)
                s.need(s.pg.evaluate("window.isSecureContext") is False, "plain http")
            fn(d)
        except Exception as e:
            traceback.print_exc()
            check(f"{n} ran to its end", False, f"{type(e).__name__}: {e}")
print(f"{'FAIL' if fails else 'PASS'} [{br}] {ran - len(fails)} of {ran}: {fails}", flush=True)
sys.exit(1 if fails or not ran else 0)
