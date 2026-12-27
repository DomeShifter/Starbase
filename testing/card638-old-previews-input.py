#!/usr/bin/env python3
"""Card 638: Drive's cards of older documents, which only have a light preview, in dark mode. Real pages, own accounts of the test server.
Exit 1: the product fails; exit 3 / INVALID: the test's own set-up failed."""
import io, json, os, sys, time, zipfile
from urllib.parse import quote
from PIL import Image
import starbase_ui

FAILS = []
B = "firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium"
OUT = os.environ.get("SBK_SHOTS", "shots")
DARK, WHITE, MIDNIGHT, PHOTO = (0x33, 0x33, 0x33), (255, 255, 255), (0x14, 0x21, 0x3D), (200, 120, 40)


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup: " + what, str(d)[:300], flush=True); sys.exit(3)


W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def run(t, props=""): return f'<w:r><w:rPr><w:sz w:val="28"/>{props}</w:rPr><w:t xml:space="preserve">{t}</w:t></w:r>'
def para(*runs): return "<w:p>" + "".join(runs) + "</w:p>"
def col(c): return f'<w:color w:val="{c}"/>'
def lit(c): return f'<w:highlight w:val="{c}"/>'
def cell(fill, *runs): return f'<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="{fill}"/></w:tcPr>{para(*runs)}</w:tc>'
def row(fill, props, *words): return "<w:tr>" + "".join(cell(fill, run(t, props)) for t in words) + "</w:tr>"


def photo():
    b = io.BytesIO(); Image.new("RGB", (400, 160), PHOTO).save(b, "PNG"); return b.getvalue()


def docx(body, png=None):
    b = io.BytesIO(); P = "http://schemas.openxmlformats.org/package/2006"
    rel = f'<Relationship Id="rId9" Type="{R}/image" Target="media/g.png"/>' if png else ""
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", f'<Types xmlns="{P}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
        z.writestr("_rels/.rels", f'<Relationships xmlns="{P}/relationships"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/_rels/document.xml.rels", f'<Relationships xmlns="{P}/relationships">{rel}</Relationships>')
        z.writestr("word/document.xml", f'<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1000" w:right="1000" w:bottom="1000" w:left="1000"/></w:sectPr></w:body></w:document>')
        if png: z.writestr("word/media/g.png", png)
    return b.getvalue()


PIC = ('<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="3810000" cy="1524000"/><wp:docPr id="1" name="G"/>'
       '<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">'
       f'<pic:nvPicPr><pic:cNvPr id="1" name="G"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip xmlns:r="{R}" r:embed="rId9"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>'
       '<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3810000" cy="1524000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>')
WORDS = para(run("The garden club meets on the first Monday of the month. New members are welcome at any time, and tools can be borrowed."))
GRID = "<w:tbl><w:tblPr/><w:tblGrid>" + '<w:gridCol w:w="3000"/>' * 3 + "</w:tblGrid>"
DOCS = {
    "Plain": WORDS * 4,
    "Heading": para(run("Summer programme", '<w:b/><w:sz w:val="52"/>' + col("2F5496"))) + WORDS + para(run("Please note", "<w:b/>" + col("C00000"))) + WORDS,
    "Table": WORDS + GRID + row("1F3864", "<w:b/>" + col("FFFFFF"), "Month", "Plants", "Seeds") + row("DDEBF7", "", "April", "12", "40") + row("FFFFFF", "", "May", "18", "25") + "</w:tbl>" + WORDS,
    "Highlights": para(run("Bring "), run("gloves", lit("yellow")), run(" and "), run("a small spade", lit("green")), run(", and "), run("water", lit("cyan")), run(" when it is "), run("very hot", lit("red")), run(".")) + WORDS,
}

with starbase_ui.Session(B, base=os.environ["SBK_BASE"], theme="dark", outdir=OUT) as u:
    rq = u.ctx.request

    def upload(folder, name, data):
        r = rq.post(u.base + f"/api/files?folder={quote(folder)}&name={name}.docx&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
        setup(r.status == 201, "upload " + name, r.status); return r.json()["id"]

    def listed(fid):
        d = rq.get(u.base + "/api/files").json(); d = d if isinstance(d, list) else d["files"]
        return {k: v for k, v in next(f for f in d if f["id"] == fid).items() if k in ("id", "name", "version", "modified", "changed_by")}

    def real(fid, dark):
        """The preview Docs itself sent for the version there is now is on the server."""
        tag = f'"d2/{listed(fid)["version"]}{"/dark" if dark else ""}"'
        return rq.get(u.base + f"/api/files/{fid}/thumb{'?dark=1' if dark else ''}", headers={"If-None-Match": tag}).status == 304

    def thumb(fid, dark):
        r = rq.get(u.base + f"/api/files/{fid}/thumb{'?dark=1' if dark else ''}"); return r.body() if r.status == 200 else b""

    def counts(): im = Image.open(io.BytesIO(u.pg.screenshot())).convert("RGB"); return {c: k for k, c in im.getcolors(1 << 24)}

    def drive(folder, colour, least):
        """Drive on this folder: how many pixels have the page's colour, white and the photo's colour."""
        u.open("drive", path=f"/?test&dir={quote(folder)}"); time.sleep(2)
        try: u.click_text("Keep the ones here")
        except Exception: pass
        n = {}
        for _ in range(15):
            n = counts()
            if n.get(colour, 0) >= least: break
            time.sleep(1)
        time.sleep(1); n = counts(); return n.get(colour, 0), n.get(WHITE, 0), n.get(PHOTO, 0)

    def paper(word):
        r = rq.post(u.base + "/api/me/settings", data=json.dumps({"changes": {"docs.page_dark": {"v": word}}}), headers={"content-type": "application/json"})
        setup(r.status == 200, "the page colour is set", r.text())

    def docs(fid): u.open(path=f"/docs/?file={fid}&test"); setup(u.wait_for(lambda: u.snapshot("pages"), 30), "the document opens")

    u.sign_in("ada"); paper("dark")
    # Docs draws both previews of each document once; the "older" ones are copies that get only the light one.
    made, old, pics = u.new_folder("Made"), u.new_folder("Older"), u.new_folder("Older with a photo")
    lights, ids = {}, {}
    for name, data in [(n, docx(b)) for n, b in DOCS.items()] + [("Photo", docx(WORDS + PIC + WORDS, photo()))]:
        fid = upload(made, name, data); docs(fid)
        setup(u.wait_for(lambda: real(fid, False) and real(fid, True), 90), f"Docs draws both previews of {name}")
        lights[name] = thumb(fid, False)
        for look, png in (("light", lights[name]), ("docs", thumb(fid, True))): open(f"{OUT}/sheet-{name}-{look}.png", "wb").write(png)
        ids[name] = upload(pics if name == "Photo" else old, name, data)
        r = rq.put(u.base + f"/api/files/{ids[name]}/thumb?version={listed(ids[name])['version']}", data=lights[name]); setup(r.status == 200, "only the light preview is there", r.text())
    before = {n: listed(i) for n, i in ids.items()}
    N = len(DOCS)
    n = drive(old, DARK, N * 8000); u.shot("drive-dark")
    check(n[0] >= N * 8000 and n[1] < 2500, "dark mode: older documents have dark cards, nobody opened them", n)
    for name in DOCS: open(f"{OUT}/sheet-{name}-made.png", "wb").write(thumb(ids[name], True))
    n = drive(pics, WHITE, 8000); u.shot("drive-photo")
    check(n[1] >= 8000 and n[2] >= 300, "one with a photo is white as before, the photo in its own colour", n)
    paper("#14213D"); n = drive(old, MIDNIGHT, N * 8000); u.shot("drive-midnight")
    check(n[0] >= N * 8000 and n[1] < 2500, "Midnight: the cards have exactly this colour", n)
    paper("white"); n = drive(old, WHITE, N * 8000); u.shot("drive-white")
    check(n[1] >= N * 8000 and n[0] >= N * 8000, "White pages: white cards", n)
    paper("dark")
    check({n: listed(i) for n, i in ids.items()} == before, "no document has another version or date")
    check(not any(real(i, True) for i in ids.values()), "none passes for the preview Docs draws")
    for name in ("Table", "Photo"):
        docs(ids[name]); check(u.wait_for(lambda: real(ids[name], True), 60), f"{name}: opened once, Docs' own dark preview comes")
        check(listed(ids[name]) == before[name], f"{name}: and the document keeps its version and date", (listed(ids[name]), before[name]))
    check(thumb(ids["Table"], True) == open(f"{OUT}/sheet-Table-docs.png", "rb").read(), "it is the same as the one of the document it was copied from")
    n = drive(pics, DARK, 8000); u.shot("drive-photo-opened")
    check(n[0] >= 8000 and n[2] >= 300, "the one with the photo is dark now, the photo unchanged", n)
sys.exit(1 if FAILS else 0)
