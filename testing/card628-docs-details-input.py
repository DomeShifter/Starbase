#!/usr/bin/env python3
"""Card 628, real input: File > Document details in Docs. Judged by docProps/core.xml of the file the server has.
 1  open by the menu, type a title at once, Save, wait until it is saved, reload: still there, and only it changed
 2  one Undo takes it back, in the file too
 3  Escape and Cancel keep nothing; Save is grey with nothing changed; a click outside leaves what was typed
 4  Author emptied: the file saved then has none, and has who saved it
 5  somebody else's title comes while ours is typed: it says so, and Save saves ours
 7  another document comes in the very frame in which Enter and letters are typed: none of them goes into it
 8  the same with the Link window (this one can be run against a build without Document details, and fails there
    if the letters go into the new document)
 6  somebody who may only look: the same window, no boxes, and the file stays as it was
Against a build without the window every one must fail (the menu has no such row).
Args: BASE_URL --browser chromium|firefox [--shots DIR] [--only 1,5] [--pictures]. Needs starbase_ui.py (~/.claude/tools)."""
import html, io, json, os, re, sys, traceback, zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c628-details", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http")).rstrip("/")
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
only = args[args.index("--only") + 1].split(",") if "--only" in args else None
fails, ran = [], 0
J = {"content-type": "application/json"}
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PACKAGE = "http://schemas.openxmlformats.org/package/2006"
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
PARAS = ["Spring garden plan", "Tea is on the long table.", "Soil and pots."]
CORE = {"title": "Spring garden plan", "subject": "", "creator": "Ada Finch", "keywords": "garden, club"}


def check(name, ok, detail=""):
    global ran
    ran += 1
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        fails.append(name)


def word_file():
    ct = "application/vnd.openxmlformats-officedocument.wordprocessingml"
    body = "".join(f"<w:p><w:r><w:t>{p}</w:t></w:r></w:p>" for p in PARAS)
    core = f'<dc:title>{CORE["title"]}</dc:title><dc:creator>{CORE["creator"]}</dc:creator><cp:keywords>{CORE["keywords"]}</cp:keywords><cp:lastModifiedBy>Bo Reed</cp:lastModifiedBy><dcterms:modified xsi:type="dcterms:W3CDTF">2026-12-25T14:21:00Z</dcterms:modified>'
    parts = {
        "[Content_Types].xml": f'<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{ct}.document.main+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="{PACKAGE}/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>',
        "word/document.xml": f'<w:document {W}><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>',
        "docProps/core.xml": f'<cp:coreProperties xmlns:cp="{PACKAGE}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">{core}</cp:coreProperties>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in parts.items():
            z.writestr(name, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + text)
    return out.getvalue()


class Doc:
    """A new copy of the document, ada's; open in the page of `who`."""

    def __init__(self, s, case, who="ada"):
        self.s, self.k = s, s.pg.keyboard
        s.pg.add_init_script(HOLD)
        self.api = s.pw.request.new_context()
        a = self.api.post(base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
        s.need(a.status == 200, "ada signed in", a.status)
        r = self.api.post(f"{base}/api/files?folder=ada&name={s.unique('c628-' + case)}.docx", data=word_file())
        s.need(r.status == 201, "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        if who != "ada":
            r = self.api.post(f"{base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {who: "view"}}), headers=J)
            s.need(r.status < 400, f"{who} may view it", (r.status, r.text()[:200]))
        self.show()

    def show(self):
        self.s.open("docs", path=f"/docs/?file={self.fid}&test")
        self.s.need(self.s.wait_for(lambda: PARAS[2] in (self.s.snapshot("text") or ""), 40), "opened")
        self.s.pg.wait_for_timeout(2500)  # the answer about the person's rights

    def shell(self): return self.s.snapshot("shell") or {}
    def window(self): return self.shell().get("details") or {}
    def fields(self): return self.window().get("fields") or {}

    def open(self):
        self.s.click_text("menu:File")
        self.s.click_text("Document details")
        self.s.need(self.s.wait_for(lambda: self.window(), 10, 0.2), "the window is open")
        self.s.pg.wait_for_timeout(500)

    def type(self, t):
        self.k.type(t, delay=25)
        self.s.pg.wait_for_timeout(500)

    def over(self, t, field=None):
        """Types `t` over all that is in the box."""
        if field:
            self.press(field)
        self.k.press("Control+a")
        self.type(t) if t else self.k.press("Delete")
        self.s.pg.wait_for_timeout(400)

    def press(self, name):
        self.s.click_text("details:" + name)
        self.s.pg.wait_for_timeout(700)

    def core(self, untouched=False):
        """What the server's file says once this page has nothing left to save."""
        want = "nothing" if untouched else "saved"
        self.s.need(self.s.wait_for(lambda: self.shell().get("saved") == want and not self.s.snapshot("dirty"), 40), want, self.shell().get("saved"))
        r = self.api.get(f"{base}/api/files/{self.fid}")
        self.s.need(r.status == 200, "the file", r.status)
        xml = zipfile.ZipFile(io.BytesIO(r.body())).read("docProps/core.xml").decode()
        get = lambda tag: html.unescape((re.search(rf"<(?:dc|cp):{tag}>([^<]*)<", xml) or [0, ""])[1])  # noqa: E731
        return {k: get(k) for k in CORE}, get("lastModifiedBy")


def one(d):
    d.open()
    d.s.shot("window")
    w = d.window()
    check("1 it shows what is in the file", d.fields() == {"title": CORE["title"], "author": CORE["creator"], "subject": "", "keywords": CORE["keywords"]}, w)
    check("1 and counts pages, words and comments", (w.get("pages"), w.get("words"), w.get("comments")) == (1, 12, 0), w)
    d.over("Autumn & winter <2>")
    d.press("save")
    check("1 Save closes it", not d.window(), d.window())
    want = {**CORE, "title": "Autumn & winter <2>"}
    core, by = d.core()
    check("1 in the file only the title is another", core == want, core)
    check("1 the page has none of it", "Autumn" not in d.s.snapshot("text"), d.s.snapshot("text"))
    d.show()
    d.open()
    check("1 after a reload it is still there", d.fields().get("title") == want["title"], d.window())
    d.k.press("Escape")


def two(d):
    d.open()
    d.over("Plants", "subject")
    d.k.press("Enter")
    d.s.pg.wait_for_timeout(700)
    core = d.core()[0]
    check("2 Enter saves", core == {**CORE, "subject": "Plants"}, core)
    d.k.press("Control+z")
    d.s.pg.wait_for_timeout(1500)
    core = d.core()[0]
    check("2 one Undo takes it back", core == CORE, core)
    d.k.press("Control+z")
    d.s.pg.wait_for_timeout(700)
    check("2 and there was only that one step", (d.s.snapshot("text") or "").count(PARAS[1]) == 1 and d.core()[0] == CORE)


def three(d):
    d.open()
    d.press("save")
    check("3 Save does nothing with nothing changed", bool(d.window()))
    d.over("Lost")
    d.s.pg.mouse.click(12, 580)
    d.s.pg.wait_for_timeout(700)
    check("3 a click outside leaves it", d.fields().get("title") == "Lost", d.window())
    d.k.press("Escape")
    d.s.pg.wait_for_timeout(700)
    check("3 Escape closes it", not d.window())
    d.open()
    check("3 what was typed is gone", d.fields().get("title") == CORE["title"], d.window())
    d.over("Lost again")
    d.press("cancel")
    check("3 Cancel closes it", not d.window())
    core, by = d.core(untouched=True)
    check("3 the file is as it was", (core, by) == (CORE, "Bo Reed"), (core, by))


def four(d):
    d.open()
    d.over("", "author")
    d.s.shot("author-emptied")
    d.press("save")
    core, by = d.core()
    check("4 the file has no author, and has who saved it", core == {**CORE, "creator": ""} and by not in ("", "Bo Reed"), (core, by))


def five(d):
    d.open()
    d.over("Ours")
    d.s.hook("file.properties", title="Theirs", keywords="tea")
    d.s.pg.wait_for_timeout(700)
    d.s.shot("changed-meanwhile")
    w = d.window()
    check("5 our words stay, the other field follows", (d.fields().get("title"), d.fields().get("keywords")) == ("Ours", "tea"), w)
    check("5 it says so at the title only", w.get("overtaken") == [True, False, False, False], w)
    d.press("save")
    core = d.core()[0]
    check("5 Save saves ours over it", core == {**CORE, "title": "Ours", "keywords": "tea"}, core)


# Frames wait while __hold is set, so that what the page is told and what is typed meanwhile come in one.
HOLD = """(() => { const raf = window.requestAnimationFrame.bind(window), kept = [];
  window.__hold = false;
  window.requestAnimationFrame = f => window.__hold ? kept.push(f) : raf(f);
  window.__go = () => { window.__hold = false; const all = kept.splice(0); all.forEach(f => raf(f)); return all.length; }; })()"""


def in_one_frame(d, first):
    """What `first` does, then Enter and letters, all in one frame."""
    pg = d.s.pg
    pg.evaluate("window.__hold = true")
    pg.wait_for_timeout(200)
    first()
    d.k.press("Enter")
    d.k.type("lost")
    pg.wait_for_timeout(200)
    held = pg.evaluate("window.__go()")
    d.s.need(held > 0, "a frame was held back", held)
    d.s.need(d.s.wait_for(lambda: PARAS[2] in (d.s.snapshot("text") or ""), 20, 0.2), "the file is on the page")
    pg.wait_for_timeout(1500)


def only_later_typing(d, n, is_open):
    check(f"{n} the window is closed", not is_open())
    text = d.s.snapshot("text") or ""
    check(f"{n} nothing typed for the window is in the document", text.split("\n")[0] == PARAS[0] and "lost" not in text, repr(text))
    d.k.type("now here ", delay=40)
    d.s.pg.wait_for_timeout(700)
    text = d.s.snapshot("text") or ""
    check(f"{n} what is typed from then on is", text.startswith("now here " + PARAS[0]) and "lost" not in text, repr(text))


def seven(d):
    """The window is open before the file has come from the server."""
    pg, waiting = d.s.pg, []
    file = lambda url: url.split("?")[0].endswith(f"/api/files/{d.fid}")  # noqa: E731
    pg.route(file, lambda r: waiting.append(r) if r.request.method == "GET" else r.continue_())
    d.s.open("docs", path=f"/docs/?file={d.fid}&test")
    d.s.need(d.s.wait_for(lambda: waiting, 40, 0.2), "the page asked for the file")
    pg.wait_for_timeout(1500)
    d.open()

    def comes():
        for r in waiting:
            r.continue_()
        pg.unroute(file)
        pg.wait_for_timeout(1500)

    in_one_frame(d, comes)
    only_later_typing(d, 7, d.window)


def eight(d):
    """The engine opens a new document; Docs brings the file's own back."""
    link = lambda: d.shell().get("link")  # noqa: E731
    d.k.press("Control+k")
    d.s.need(d.s.wait_for(link, 10, 0.2), "the Link window is open")
    d.type("example.com")
    in_one_frame(d, lambda: d.s.pg.evaluate(f"() => {{ {d.s.hookname}.run('file.new', {{}}); }}"))
    only_later_typing(d, 8, link)


def six(d):
    d.open()
    d.s.shot("viewer")
    check("6 nothing can be changed", d.window().get("editable") == [False] * 4, d.window())
    d.s.click_text("details:title")
    d.type("x")
    check("6 typing does nothing", d.fields().get("title") == CORE["title"], d.window())
    d.press("close")
    check("6 Close closes it", not d.window())
    core, by = d.core(untouched=True)
    check("6 the file is as it was", (core, by) == (CORE, "Bo Reed"), (core, by))


def session(theme, who):
    s = U.Session(br, base=base, outdir="shots", theme=theme)
    with s.setup():
        s.base = base  # plain http by the server's address, not localhost
        s.sign_in(who)
        s.pg.set_viewport_size({"width": 1200, "height": 700})
    return s


if "--pictures" in args:
    for theme in ("light", "dark"):
        for who in ("ada", "bob"):
            with session(theme, who) as s:
                d = Doc(s, "pic", who)
                d.open()
                s.shot(f"{theme}-{'viewer' if who == 'bob' else 'window'}")
                if who == "ada":
                    d.over("", "author")
                    s.shot(f"{theme}-author-emptied")
                    d.over("Autumn", "title")
                    s.hook("file.properties", title="Winter")
                    s.pg.wait_for_timeout(700)
                    s.shot(f"{theme}-changed-meanwhile")
    sys.exit(0)

for who, cases in (("ada", (("1", one), ("2", two), ("3", three), ("4", four), ("5", five), ("7", seven), ("8", eight))), ("bob", (("6", six),))):
    if only and not any(n in only for n, _ in cases):
        continue
    with session("light", who) as s:
        for n, fn in cases:
            if only and n not in only:
                continue
            try:
                with s.setup():
                    d = Doc(s, n, who)
                fn(d)
            except Exception as e:
                traceback.print_exc()
                check(f"{n} ran to its end", False, f"{type(e).__name__}: {e}")
print(f"{'FAIL' if fails else 'PASS'} [{br}] {ran - len(fails)} of {ran}: {fails}", flush=True)
sys.exit(1 if fails or not ran else 0)
