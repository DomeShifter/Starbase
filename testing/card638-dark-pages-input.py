#!/usr/bin/env python3
"""Card 638: the page colour in dark mode, and Drive's preview pictures of documents. Real clicks, own accounts of the test server.
Exit 1: the product fails; exit 3 / INVALID: the test's own set-up failed."""
import io, json, os, sys, time, zipfile
from PIL import Image
from starbase_browser import unique_name
import starbase_ui

FAILS, MINE = [], []
B = "firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium"
DARK, WHITE = (0x33, 0x33, 0x33), (255, 255, 255)


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup: " + what, str(d)[:300], flush=True); sys.exit(3)


W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def run(t, props=""): return f'<w:r><w:rPr>{props}</w:rPr><w:t xml:space="preserve">{t}</w:t></w:r>'
def para(*runs): return "<w:p>" + "".join(runs) + "</w:p>"
def col(c): return f'<w:color w:val="{c}"/>'
def cell(fill, *runs): return f'<w:tc><w:tcPr><w:tcW w:w="2200" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="{fill}"/></w:tcPr>{para(*runs)}</w:tc>'


def graph():
    """A graph as a program saves it: black lines, nothing behind them."""
    im = Image.new("RGBA", (400, 160), (0, 0, 0, 0))
    for x in range(10, 390):
        for y in (150, 149, 140 - x // 4, 141 - x // 4): im.putpixel((x, y), (0, 0, 0, 255))
    b = io.BytesIO(); im.save(b, "PNG"); return b.getvalue()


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


def colours():
    names = ["000000", "C00000", "FF0000", "FFC000", "FFFF00", "92D050", "00B050", "00B0F0", "0070C0", "002060", "7030A0", "FFFFFF"]
    marks = ["yellow", "green", "cyan", "magenta", "darkBlue", "darkRed", "lightGray", "black"]
    table = "<w:tbl><w:tblPr/><w:tblGrid>" + '<w:gridCol w:w="2200"/>' * 4 + "</w:tblGrid><w:tr>" + "".join(cell("1F3864", run(t, "<w:b/>" + col("FFFFFF"))) for t in ("Group", "Mean", "SD", "n")) + "</w:tr>"
    for i, fill in enumerate(("DDEBF7", "FFFFFF", "FFF2CC")):
        table += "<w:tr>" + "".join(cell(fill, run(t)) for t in (("Sleep", "Awake", "Control")[i], "12.4", "3.1", "40")) + "</w:tr>"
    return docx(para(run("Sleep and memory", '<w:b/><w:sz w:val="40"/>' + col("2F5496"))) + para(run("Learning during sleep improved recall in both groups. "), run("See the full results", '<w:u w:val="single"/>' + col("0563C1")))
                + para(*[run(f"{n} ", col(n)) for n in names]) + para(*[run(f"{m} ", f'<w:highlight w:val="{m}"/>') for m in marks]) + table + "</w:tbl>" + para(run(" ")) + PIC, graph())


def long_text():
    import random
    rnd = random.Random(638); words = "measured memory attention participants reading effect between groups results suggest that learning during sleep improved recall although variance remained high".split()
    return docx("".join(para(run(" ".join(rnd.choice(words) for _ in range(110)))) for _ in range(12)))


with starbase_ui.Session(B, base=os.environ["SBK_BASE"], theme="dark", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
    rq = u.ctx.request

    def upload(base, data):
        r = rq.post(u.base + f"/api/files?name={unique_name(base)}.docx&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
        setup(r.status in (200, 201), "upload " + base, r.status); MINE.append(r.json()["id"]); return r.json()

    def thumbs(fid):
        out = {}
        for look, q in (("L", ""), ("D", "?dark=1")):
            r = rq.get(u.base + f"/api/files/{fid}/thumb{q}")
            out[look] = (r.headers.get("etag", ""), len(r.body())) if r.status == 200 else None
        return out

    def both_of(fid, version):
        """Both pictures are there, each with the tag of its own look of `version`."""
        t = thumbs(fid); return all(t.values()) and t["L"][0].strip('W/"').endswith("/" + version) and t["D"][0].strip('W/"').endswith(f"/{version}/dark")

    def puts(do):
        """Which pictures the page sends while `do` runs."""
        seen = []; f = lambda r: "/thumb" in r.url and r.method == "PUT" and seen.append("D" if "dark=1" in r.url else "L")
        u.pg.on("request", f); do(); u.pg.remove_listener("request", f); return seen

    def info(fid):
        r = rq.get(u.base + "/api/files"); d = r.json(); d = d if isinstance(d, list) else d.get("files", [])
        f = next((f for f in d if f.get("id") == fid), {}); return {k: v for k, v in f.items() if k in ("version", "modified", "updated", "mtime", "modified_ms")}

    def page():
        """The colour in the page's empty top margin."""
        x, y, w, h = u.snapshot("pages")[0]; ox, oy = u.origin()
        im = Image.open(io.BytesIO(u.pg.screenshot())).convert("RGB")
        return im.getpixel((int(ox + x + w / 2), int(oy + max(y, 0) + 20)))

    def is_page(c, secs=8): return u.wait_for(lambda: page() == c, secs)
    def docs(fid): u.open(path=f"/docs/?file={fid}&test"); setup(u.wait_for(lambda: u.snapshot("pages"), 30), "the document opens"); time.sleep(2)

    def choose(which):
        u.click_text("menu:View"); time.sleep(1); u.click_text("Page colour in dark mode..."); time.sleep(2)
        u.shot(f"settings-page-{which}"); u.click_text(f"settings:page-{which}"); time.sleep(1); u.key("Escape"); time.sleep(1)

    def scheme(which):
        """Light or dark mode chosen in another tab: this one hears it while the document is open."""
        u.pg.evaluate("w => { localStorage.setItem('starbase.scheme', w); window.dispatchEvent(new StorageEvent('storage', {key: 'starbase.scheme', newValue: w})) }", which); time.sleep(1)

    def drive_asks():
        """Which looks Drive asks for, of the documents made here (a presentation has one picture only)."""
        seen = []; f = lambda r: "/thumb" in r.url and any(i in r.url for i in MINE) and r.method == "GET" and seen.append("D" if "dark=1" in r.url else "L")
        u.pg.on("request", f); u.open("drive"); time.sleep(6); u.pg.remove_listener("request", f); return seen

    u.sign_in("ada")
    # Previews first: they do not need the new setting, so today's version is judged on them too.
    big = upload("page-long", long_text()); before = info(big["id"])
    setup(thumbs(big["id"]) == {"L": None, "D": None}, "an uploaded document has no pictures yet")
    docs(big["id"])
    check(u.wait_for(lambda: all(thumbs(big["id"]).values()), 40), "opening a document without pictures makes both", thumbs(big["id"]))
    check(all(t and t[1] > 65536 for t in thumbs(big["id"]).values()), "both are above 64 KB and arrived", thumbs(big["id"]))
    check(info(big["id"]) == before and before, "opening changed neither version nor Modified", (before, info(big["id"])))
    had = thumbs(big["id"]); x, y, w, h = u.snapshot("pages")[0]; ox, oy = u.origin()
    u.click_xy(ox + x + w / 2, oy + y + 150); u.pg.keyboard.type("Changed "); time.sleep(.5); u.pg.keyboard.press("Control+s")
    setup(u.wait_for(lambda: u.snapshot("dirty") is False, 20), "saved"); time.sleep(2)
    u.pg.keyboard.type("again "); u.pg.keyboard.press("Control+s"); setup(u.wait_for(lambda: u.snapshot("dirty") is False, 20), "saved again")
    u.open("drive"); time.sleep(5); now = thumbs(big["id"])
    print("after leaving at once:", had, now, flush=True)
    docs(big["id"])
    last = info(big["id"]).get("version"); setup(last and last != before["version"], "the server has the new version", (before, last))
    check(u.wait_for(lambda: both_of(big["id"], last), 45), "after leaving at once and opening again both pictures are of the last version", (last, thumbs(big["id"])))

    # A viewer sends nothing; the same reading sees the owner's two.
    seen = upload("page-viewer", colours())
    r = rq.post(u.base + f"/api/files/{seen['id']}/sharing", data=json.dumps({"people": {"bob": "view"}}), headers={"content-type": "application/json"})
    setup(r.status < 400, "shared with a viewer", r.status)
    u.sign_in("bob"); n = puts(lambda: (docs(seen["id"]), time.sleep(12))); u.sign_in("ada")
    check(n == [] and thumbs(seen["id"]) == {"L": None, "D": None}, "a viewer's page sends no pictures", (n, thumbs(seen["id"])))
    n = puts(lambda: (docs(seen["id"]), time.sleep(12)))
    check(sorted(n) == ["D", "L"], "the owner's page sends both", n)

    f = upload("page-colours", colours()); docs(f["id"]); time.sleep(4)
    check(is_page(DARK), "dark mode: the page is dark", page())
    u.shot("document-dark"); u.pg.keyboard.press("Control+a"); time.sleep(1); u.shot("document-dark-selected")
    # Typing and undo on the dark page.
    u.pg.keyboard.press("Control+Home"); u.pg.keyboard.type("Typed "); time.sleep(1); u.shot("document-dark-typed")
    check(u.snapshot("dirty") is True and is_page(DARK), "typed on the dark page", u.snapshot("dirty"))
    for _ in range(6): u.pg.keyboard.press("Control+z")
    time.sleep(1); u.shot("document-dark-undone"); check(is_page(DARK), "undo leaves the page dark", page())
    u.pg.keyboard.press("Control+s"); u.wait_for(lambda: u.snapshot("dirty") is False, 20)
    dirty = u.snapshot("dirty")
    try: choose("white")
    except Exception as e: check(False, "View > Page colour in dark mode opens the setting", e)
    else:
        check(is_page(WHITE), "White: the page is white at once", page()); u.shot("document-white")
        check(u.snapshot("dirty") == dirty is False, "the setting does not change the document", (dirty, u.snapshot("dirty")))
        time.sleep(3); docs(f["id"]); check(is_page(WHITE), "White is kept after a reload", page())
        asks = drive_asks(); check(asks and set(asks) == {"L"}, "White: Drive asks for the white pictures", asks); u.shot("drive-white")
        docs(f["id"]); choose("dark"); check(is_page(DARK), "Dark again", page()); time.sleep(3)
        scheme("light"); check(is_page(WHITE), "light mode while open: white", page())
        scheme("dark"); check(is_page(DARK), "dark mode again: dark", page())
        asks = drive_asks(); check("D" in asks and "L" not in asks, "Dark: Drive asks for the dark pictures", asks); time.sleep(3); u.shot("drive-dark")
        docs(f["id"]); choose("white"); time.sleep(3)
        u.sign_in("bob"); g = upload("page-bob", colours()); docs(g["id"])
        check(is_page(DARK), "another account has its own setting: dark", page())
        u.sign_in("ada"); docs(f["id"]); choose("dark"); time.sleep(3)
sys.exit(1 if FAILS else 0)
