#!/usr/bin/env python3
"""Card 628, real input: File > Download > Word (and PDF), without names, in Docs. Judged by the file the browser saved, unpacked and searched.
 1  the menu, the window, Download: one file under the document's name, no `Zq...` in any part, the words and the title still there;
    the ordinary Word download right after it has the names; after a reload the document on the server has them all
 2  Cancel, Escape and a click outside give no file; Enter gives one, and what is typed next goes on in the page, not in the copy
 3  somebody who may only look can do it too
 4  the PDF: no `Zq...` in any object, also the packed ones; the ordinary PDF right after it has the author, and the same pages;
    the server's file and the document stay as they are; with comments printed it is another PDF, still without names
 5  the PDF for somebody who may only look
 6  the PDF while the colour emoji font is still on its way: it waits, and what comes is the one without names
Against a build without it every one must fail (the menu has no such row).
Args: BASE_URL --browser chromium|firefox [--shots DIR] [--only 1,2] [--pictures]. Needs starbase_ui.py (~/.claude/tools)."""
import base64, html, io, json, os, re, shutil, sys, traceback, zipfile, zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c628-nameless", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http")).rstrip("/")
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
only = args[args.index("--only") + 1].split(",") if "--only" in args else None
fails, ran = [], 0
J = {"content-type": "application/json"}
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PACKAGE = "http://schemas.openxmlformats.org/package/2006"
CT = "application/vnd.openxmlformats-officedocument"
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="' + OFFICE + '"'
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAEklEQVR4nGP4z8AARwjWfwYGAG+qB/lC/d2tAAAAAElFTkSuQmCC")
PICTURE = ('<w:r><w:drawing xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><wp:inline><wp:extent cx="800000" cy="400000"/><wp:docPr id="7" name="zqphoto.png"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">'
           '<pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="7" name="zqphoto.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rPic"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="800000" cy="400000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')
WHEN = 'w:date="2026-12-01T10:00:00Z"'
NAMES = ["ZqCreator", "ZqLast", "ZqDescription", "ZqCompany", "ZqManager", "ZqCustom", "ZqComment", "ZqInitials", "ZqInsert", "ZqDelete", "ZqHeader", "ZqVariable", "ZqStore", "zqphoto"]
STAYS = ["Spring garden plan", "Tea is on the long table.", "Soil and pots.", "Which table?", "KxHeader"]


def check(name, ok, detail=""):
    global ran
    ran += 1
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        fails.append(name)


def word_file(more=""):
    p = lambda t: f"<w:p>{t}</w:p>"  # noqa: E731
    r = lambda t: f"<w:r><w:t>{t}</w:t></w:r>"  # noqa: E731
    body = (p(r("Spring garden plan")) + p('<w:commentRangeStart w:id="1"/>' + r(STAYS[1]) + '<w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r>')
            + p(r(STAYS[2]) + f'<w:ins w:id="5" w:author="ZqInsert" {WHEN}>{r("More pots.")}</w:ins><w:del w:id="6" w:author="ZqDelete" {WHEN}><w:r><w:delText>Old</w:delText></w:r></w:del>') + p(PICTURE) + (p(more if more.startswith("<") else r(more)) if more else ""))
    rel = lambda i, kind, to: f'<Relationship Id="{i}" Type="{kind if "://" in kind else OFFICE + "/" + kind}" Target="{to}"/>'  # noqa: E731
    rels = lambda *a: f'<Relationships xmlns="{PACKAGE}/relationships">{"".join(a)}</Relationships>'  # noqa: E731
    over = {"/word/document.xml": "wordprocessingml.document.main", "/word/comments.xml": "wordprocessingml.comments", "/word/header1.xml": "wordprocessingml.header",
            "/word/settings.xml": "wordprocessingml.settings", "/docProps/app.xml": "extended-properties", "/docProps/custom.xml": "custom-properties"}
    core = '<dc:title>Spring garden plan</dc:title><dc:creator>ZqCreator</dc:creator><dc:description>ZqDescription</dc:description><cp:lastModifiedBy>ZqLast</cp:lastModifiedBy>'
    parts = {
        "[Content_Types].xml": f'<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>' + "".join(f'<Override PartName="{k}" ContentType="{CT}.{v}+xml"/>' for k, v in over.items()) + "</Types>",
        "_rels/.rels": rels(rel("rId1", "officeDocument", "word/document.xml"), rel("rId2", PACKAGE + "/relationships/metadata/core-properties", "docProps/core.xml"), rel("rId3", "extended-properties", "docProps/app.xml"), rel("rId4", "custom-properties", "docProps/custom.xml")),
        "word/document.xml": f'<w:document {W}><w:body>{body}<w:sectPr><w:headerReference w:type="default" r:id="rHead"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>',
        "word/_rels/document.xml.rels": rels(rel("rCom", "comments", "comments.xml"), rel("rHead", "header", "header1.xml"), rel("rSet", "settings", "settings.xml"), rel("rPic", "image", "media/zqphoto.png"), rel("rXml", "customXml", "../customXml/item1.xml")),
        "word/comments.xml": f'<w:comments {W}><w:comment w:id="1" w:author="ZqComment" w:initials="ZqInitials" {WHEN}>{p(r("Which table?"))}</w:comment></w:comments>',
        "word/header1.xml": f'<w:hdr {W}>{p(r("KxHeader") + f"""<w:ins w:id="7" w:author="ZqHeader" {WHEN}>{r("new")}</w:ins>""")}</w:hdr>',
        "word/settings.xml": f'<w:settings {W}><w:docVars><w:docVar w:name="who" w:val="ZqVariable"/></w:docVars></w:settings>',
        "docProps/core.xml": f'<cp:coreProperties xmlns:cp="{PACKAGE}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">{core}</cp:coreProperties>',
        "docProps/app.xml": '<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Manager>ZqManager</Manager><Company>ZqCompany</Company></Properties>',
        "docProps/custom.xml": '<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" name="Checked by"><vt:lpwstr>ZqCustom</vt:lpwstr></property></Properties>',
        "customXml/item1.xml": "<a>ZqStore</a>",
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in parts.items():
            z.writestr(name, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + text)
        z.writestr("word/media/zqphoto.png", PNG)
    return out.getvalue()


def everything(data):
    """Every part's name and text, as it is and with &...; read."""
    out = {}
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        assert z.testzip() is None, "a damaged file"
        for n in z.namelist():
            t = z.read(n).decode("utf-8", "replace")
            out[n] = n + "\n" + t + "\n" + html.unescape(t)
    return out


def packed(pdf):
    """Every packed part of a PDF, unpacked; the page's drawing orders, pictures, letters."""
    out, at = [], 0
    while (m := re.compile(rb"stream\r?\n").search(pdf, at)):
        end = pdf.index(b"endstream", m.end())
        if b"FlateDecode" in pdf[pdf.rindex(b" obj", 0, m.start()):m.start()]:
            out.append(zlib.decompressobj().decompress(pdf[m.end():end]))
        at = end + 9
    return out


def names_in_pdf(pdf):
    """Made-up names in it, in one-byte and two-byte letters. (Two letters by themselves also come up in a font's tag.)"""
    assert pdf.startswith(b"%PDF") and b"%%EOF" in pdf[-64:], "a damaged PDF"
    parts = packed(pdf)
    assert len(parts) > 3, "nothing was unpacked"
    # The file's own number is a checksum in base64, another one every second: letters by chance, never a name.
    ids = re.findall(rb"/ID\s*\[([^\]]*)\]", pdf)
    bare = pdf
    for number in set(re.findall(rb"\(([A-Za-z0-9+/]{22}==)\)", ids[-1] if ids else b"")):
        bare = bare.replace(number, b" ")
    texts = [t.replace(b"\0", b"") for t in [bare] + parts]
    texts += [bytes.fromhex(h.decode()).replace(b"\0", b"") for t in [bare] + parts for h in re.findall(rb"<((?:[0-9A-Fa-f]{2}){4,})>", t)]
    return sorted({m.decode() for t in texts for m in re.findall(rb"[Zz]q[A-Za-z]{3,}", t)})


def found(data, words):
    parts = everything(data)
    return [w for w in words if any(w.lower() in t.lower() for t in parts.values())]


class Doc:
    """A new copy of the document, ada's; open in the page of `who`. `got`: what the browser saved."""

    def __init__(self, s, case, who="ada", more=""):
        self.s, self.k, self.got = s, s.pg.keyboard, []
        s.pg.on("download", lambda d: self.got.append(d))
        self.api = s.pw.request.new_context()
        a = self.api.post(base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
        s.need(a.status == 200, "ada signed in", a.status)
        self.name = s.unique("c628n-" + case)
        r = self.api.post(f"{base}/api/files?folder=ada&name={self.name}.docx", data=word_file(more))
        s.need(r.status == 201, "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        if who != "ada":
            r = self.api.post(f"{base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {who: "view"}}), headers=J)
            s.need(r.status < 400, f"{who} may view it", (r.status, r.text()[:200]))
        self.show()

    def show(self):
        self.s.open("docs", path=f"/docs/?file={self.fid}&test")
        self.s.need(self.s.wait_for(lambda: STAYS[2] in (self.s.snapshot("text") or ""), 40), "opened")
        self.s.pg.wait_for_timeout(2500)

    def shell(self): return self.s.snapshot("shell") or {}
    def window(self): return self.shell().get("withoutNames")
    def server(self): return self.api.get(f"{base}/api/files/{self.fid}").body()

    def menu(self, row):
        self.s.click_text("menu:File")
        self.s.click_text("Download")
        self.s.pg.wait_for_timeout(400)
        self.s.click_text(row)
        self.s.pg.wait_for_timeout(700)

    def open(self, kind="Word"):
        self.menu(kind + ", without names")
        self.s.need(self.s.wait_for(self.window, 10, 0.2), "the window is open")
        self.s.pg.wait_for_timeout(500)

    def press(self, name):
        self.s.click_text("nameless:" + name)
        self.s.pg.wait_for_timeout(700)

    def files(self, n):
        self.s.wait_for(lambda: len(self.got) >= n, 20, 0.3)
        self.s.pg.wait_for_timeout(1500)
        return [(d.suggested_filename, open(d.path(), "rb").read()) for d in self.got]


def one_file(d, n):
    files = d.files(1)
    check(f"{n} one file, called as the document and \"without names\"", [f[0] for f in files] == [d.name + " without names.docx"], [f[0] for f in files])
    data = files[0][1]
    check(f"{n} no name in any part of it", not found(data, ["Zq"]), found(data, NAMES))
    check(f"{n} the picture is in it, under another name", [z.read(i) for z in [zipfile.ZipFile(io.BytesIO(data))] for i in z.namelist() if "/media/" in i] == [PNG])
    check(f"{n} all the words are", found(data, STAYS) == STAYS, found(data, STAYS))
    return data


def one(d):
    d.open()
    d.s.shot("window")
    w = d.window()
    check("1 it counts whose names go", (w["comments"], w["suggestions"], w["problem"]) == (1, 3, ""), w)
    check("1 nothing is saved before Download", not d.got)
    d.press("download")
    check("1 Download closes it", not d.window(), d.window())
    data = one_file(d, 1)
    shutil.copy(d.got[0].path(), f"shots/{br}-without-names.docx")
    d.menu("Microsoft Word (.docx)")
    files = d.files(2)
    check("1 the ordinary download has the names (the search finds them)", len(files) == 2 and len(found(files[1][1], NAMES)) >= len(NAMES) - 1, [found(f[1], NAMES) for f in files[1:]])
    check("1 the file on the server still has them", len(found(d.server(), NAMES)) >= len(NAMES) - 1, found(d.server(), NAMES))
    d.show()
    d.open()
    check("1 and so has the document after a reload", d.window()["comments"] == 1 and "ZqComment" in str(d.s.hook("review.comments")), d.window())
    d.k.press("Escape")
    return data


def two(d):
    before = d.server()
    d.open()
    d.press("cancel")
    check("2 Cancel closes it", not d.window())
    d.open()
    d.k.press("Escape")
    d.s.pg.wait_for_timeout(700)
    check("2 Escape closes it", not d.window())
    d.open()
    d.s.pg.mouse.click(12, 580)
    d.s.pg.wait_for_timeout(700)
    check("2 a click outside closes it", not d.window())
    check("2 no file from any of them, and the server's is untouched", not d.got and d.server() == before, len(d.got))
    d.open()
    d.k.press("Enter")
    d.k.type("After ", delay=40)
    d.s.pg.wait_for_timeout(700)
    data = one_file(d, 2)
    text = d.s.snapshot("text") or ""
    check("2 what is typed after it goes on in the page", "After " in text and not found(data, ["After "]), text[:80])


def three(d):
    before = d.server()
    d.open()
    d.s.shot("viewer")
    d.press("download")
    one_file(d, 3)
    check("3 the file is as it was", d.server() == before)


def pdf_file(d, n):
    files = d.files(1)
    check(f"{n} one file, called as the document and \"without names\"", [f[0] for f in files] == [d.name + " without names.pdf"], [f[0] for f in files])
    data = files[0][1]
    check(f"{n} no name in any object of the PDF", names_in_pdf(data) == [], names_in_pdf(data))
    check(f"{n} the title is in it", b"Spring garden plan" in data)
    return data


def four(d):
    before = d.server()
    d.open("PDF")
    d.s.shot("pdf-window")
    w = d.window()
    check("4 the window is the PDF's", w["pdf"] and (w["comments"], w["suggestions"], w["problem"]) == (1, 3, ""), w)
    d.press("download")
    check("4 Download closes it", not d.window(), d.window())
    data = pdf_file(d, 4)
    shutil.copy(d.got[0].path(), f"shots/{br}-without-names.pdf")
    d.menu("PDF document (.pdf)")
    files = d.files(2)
    check("4 the ordinary PDF names the author (the search finds it)", len(files) == 2 and "ZqCreator" in names_in_pdf(files[1][1]), [names_in_pdf(f[1]) for f in files[1:]])
    check("4 its pages are the same", len(files) == 2 and packed(files[1][1]) == packed(data), [len(packed(f[1])) for f in files])
    check("4 the file on the server is as it was", d.server() == before)
    check("4 the document still has its names", "ZqComment" in str(d.s.hook("review.comments")))
    d.s.hook("file.printMarkup", value=True)
    d.open("PDF")
    d.s.shot("pdf-window-comments")
    d.press("download")
    files = d.files(3)
    check("4 with comments printed: another PDF, no name in it", len(files) == 3 and packed(files[2][1]) != packed(data) and names_in_pdf(files[2][1]) == [], len(files))
    shutil.copy(d.got[-1].path(), f"shots/{br}-without-names-comments.pdf")


def five(d):
    before = d.server()
    d.open("PDF")
    d.s.shot("pdf-window-fields")
    check("5 the window says that fields come out empty", d.window()["fields"], d.window())
    d.press("download")
    pdf_file(d, 5)
    shutil.copy(d.got[0].path(), f"shots/{br}-without-names-fields.pdf")
    check("5 the file is as it was", d.server() == before)


def six(d):
    bar = lambda: (d.s.snapshot("bar") or {}).get("text") or ""  # noqa: E731
    d.open("PDF")
    d.press("download")
    d.s.need(d.s.wait_for(lambda: HELD, 8, 0.2), "the font is on its way")
    check("6 it says that it is preparing, and nothing is made yet", d.s.wait_for(lambda: "Preparing the PDF" in bar(), 5, 0.1) and not d.got, (bar(), len(d.got)))
    for r in HELD:
        r.continue_()
    pdf_file(d, 6)
    check("6 nothing is left in the bar", bar() == "", bar())


HELD = []
# As Word writes a field: with the text it last showed.
FIELDS = "".join(f"""<w:r><w:t xml:space="preserve">{label}</w:t></w:r><w:fldSimple w:instr=" {code} "><w:r><w:t>{shown}</w:t></w:r></w:fldSimple>""" for label, code, shown in (("By: ", "AUTHOR", "ZqShownAuthor"), (" For: ", "DOCPROPERTY Company", "ZqShownCompany"), (" End", "TITLE", "Spring garden plan")))


def session(theme, who, size=(1200, 700)):
    s = U.Session(br, base=base, outdir="shots", theme=theme)
    with s.setup():
        s.base = base  # plain http by the server's address, not localhost
        s.sign_in(who)
        s.pg.set_viewport_size({"width": size[0], "height": size[1]})
    return s


if "--pictures" in args:
    for theme in ("light", "dark"):
        for size in ((1200, 700), (1440, 900)):
            with session(theme, "ada", size) as s:
                d = Doc(s, "pic")
                d.open()
                s.shot(f"{theme}-{size[0]}")
                d.press("cancel")
                d.open("PDF")
                s.shot(f"{theme}-{size[0]}-pdf")
                if size[0] == 1440:
                    d.press("cancel")
                    s.click_text("menu:File")
                    s.click_text("Download")
                    s.pg.wait_for_timeout(700)
                    s.shot(f"{theme}-menu")
    sys.exit(0)

for who, cases in (("ada", (("1", one), ("2", two), ("4", four), ("6", six))), ("bob", (("3", three), ("5", five)))):
    if only and not any(n in only for n, _ in cases):
        continue
    with session("light", who) as s:
        for n, fn in cases:
            if only and n not in only:
                continue
            try:
                with s.setup():
                    if n == "6":
                        s.ctx.route("**/emoji/*.ttf", lambda r: HELD.append(r))
                    d = Doc(s, n, who, {"6": "Party \U0001F389", "5": FIELDS}.get(n, ""))
                fn(d)
            except Exception as e:
                traceback.print_exc()
                check(f"{n} ran to its end", False, f"{type(e).__name__}: {e}")
print(f"{'FAIL' if fails else 'PASS'} [{br}] {ran - len(fails)} of {ran}: {fails}", flush=True)
sys.exit(1 if fails or not ran else 0)
