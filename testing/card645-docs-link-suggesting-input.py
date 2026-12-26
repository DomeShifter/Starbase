#!/usr/bin/env python3
"""Card 645, part 2b, real input: a link put in while Suggesting, right behind words that are struck out.
Somebody turns Suggesting on, deletes a word with the keyboard, and with Ctrl+K puts a link in right behind it. Then:
 a  Accept all: the word is gone, the link is there, in the page and in the saved file
 r  Reject all: the word is back as ordinary text, the link is gone
 u  one Undo: the link is gone, the struck word is still struck
 s  saved without deciding: the file has the link as an insertion and the word as a deletion, apart from each other
Before the repair a, r, u and s fail (a: the link goes with the struck word; r: it stays or its text does).
Args: BASE_URL --browser chromium|firefox [--shots DIR] [--only a,u]. Needs starbase_ui.py (~/.claude/tools)."""
import html, io, json, os, re, sys, time, traceback, zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c645d-link", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http")).rstrip("/")
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
only = args[args.index("--only") + 1].split(",") if "--only" in args else None
fails, ran = [], 0
J = {"content-type": "application/json"}
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PARAS = [("Heading1", "Plan"), ("", "The *shared garden* shed has a key."), ("Heading1", "Costs"), ("", "Soil and pots."),
         ("Heading2", "Tools"), ("", "A spade."), ("Heading1", "Summer"), ("", "Open on Sundays.")]
GONE = (4, 11)  # "shared " in paragraph 1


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
        r = self.api.post(f"{base}/api/files?folder=ada&name={s.unique('c645d-' + case)}.docx", data=word_file())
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
    def changes(self): return [(g["kind"], g["old"], g["new"]) for g in self.s.hook("review.trackedSuggestions") or []]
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


TEXT = "The shared garden shed has a key."
LEFT = "The garden shed has a key."
LINK = "example.com"


def suggested(d):
    """Suggesting on, "shared " deleted, a link behind it. The mode comes through the page's command, the rest by keys."""
    d.s.hook("review.trackChanges", value=True)
    d.select(1, *GONE)
    d.k.press("Delete")
    d.s.pg.wait_for_timeout(500)
    had = d.changes()  # The page's text leaves struck words out, so the suggestions are asked for.
    d.s.need(had == [("delete", "shared ", "")] and d.lines()[1] == LEFT, "the deletion is a suggestion", (had, d.lines()[1]))
    d.select(1, GONE[1], GONE[1])
    d.s.need(d.open(), "Ctrl+K opens the Link window")
    d.type(LINK)
    d.k.press("Enter")
    d.s.pg.wait_for_timeout(800)
    d.s.shot("link-behind-strike")
    seen = d.lines()[1]
    check("the link shows, not struck", seen == TEXT.replace("shared ", LINK), seen)


def struck(xml): return "".join(re.findall(r"<w:delText(?: [^>]*)?>([^<]*)<", xml))
def inserted(xml): return "".join(words(p) for p in re.findall(r"<w:ins [^>]*?[^/]>.*?</w:ins>", xml, re.S))


def accept(d):
    suggested(d)
    d.s.hook("review.acceptAll")
    links, paras, xml = d.saved()
    check("a the link is there and goes to its address", [(g.rstrip("/"), w) for g, w in links] == [("https://" + LINK, LINK)], links)
    check("a the struck word is gone, all else is as it was", paras[1] == TEXT.replace("shared ", LINK), paras[1])
    check("a nothing is left to decide", not struck(xml) and not inserted(xml), xml[-1500:])


def reject(d):
    suggested(d)
    d.s.hook("review.rejectAll")
    links, paras, xml = d.saved()
    check("r the link is gone, the struck word is back", links == [] and paras[1] == TEXT, (links, paras[1]))
    check("r nothing is left to decide", not struck(xml) and not inserted(xml), xml[-1500:])


def undo(d):
    suggested(d)
    d.k.press("Control+z")
    d.s.pg.wait_for_timeout(700)
    links, paras, xml = d.saved()
    check("u one Undo takes the link out", links == [] and d.lines()[1] == LEFT, (links, d.lines()[1]))
    check("u the word is still struck", struck(xml) == "shared " and paras[1] == LEFT, (struck(xml), paras[1]))


def stored(d):
    suggested(d)
    links, _, xml = d.saved()
    check("s the file has the link as an insertion", inserted(xml) == LINK and [w for _, w in links] == [LINK], (inserted(xml), links))
    check("s only the word is a deletion", struck(xml) == "shared ", struck(xml))


with U.Session(br, base=base, outdir="shots", theme="light") as s:
    with s.setup():
        s.base = base  # plain http by the server's address, not localhost
        s.sign_in("ada")
        s.pg.set_viewport_size({"width": 1200, "height": 600})
    for n, fn in (("a", accept), ("r", reject), ("u", undo), ("s", stored)):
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
