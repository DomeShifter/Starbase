#!/usr/bin/env python3
"""Card 638: any page colour in dark mode, and cards in Drive that match it. Real mouse and keys, own accounts of the test server.
Exit 1: the product fails; exit 3 / INVALID: the test's own set-up failed."""
import io, json, os, sys, time, zipfile
from PIL import Image
from starbase_browser import unique_name
import starbase_ui

FAILS, MINE = [], []
B = "firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium"
DARK, WHITE = (0x33, 0x33, 0x33), (255, 255, 255)
MIDNIGHT, CREAM = (0x14, 0x21, 0x3D), (0xFA, 0xF0, 0xDC)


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


PHOTO = (200, 120, 40)


def photo():
    b = io.BytesIO(); Image.new("RGB", (400, 160), PHOTO).save(b, "PNG"); return b.getvalue()


def docx(body, png=None, notes=None):
    b = io.BytesIO(); P = "http://schemas.openxmlformats.org/package/2006"
    rel = f'<Relationship Id="rId9" Type="{R}/image" Target="media/g.png"/>' if png else ""
    kind = ""
    if notes:
        rel += f'<Relationship Id="rId8" Type="{R}/comments" Target="comments.xml"/>'
        kind = '<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>'
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", f'<Types xmlns="{P}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>{kind}</Types>')
        z.writestr("_rels/.rels", f'<Relationships xmlns="{P}/relationships"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/_rels/document.xml.rels", f'<Relationships xmlns="{P}/relationships">{rel}</Relationships>')
        z.writestr("word/document.xml", f'<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1000" w:right="1000" w:bottom="1000" w:left="1000"/></w:sectPr></w:body></w:document>')
        if png: z.writestr("word/media/g.png", png)
        if notes: z.writestr("word/comments.xml", f'<w:comments xmlns:w="{W}">' + "".join(f'<w:comment w:id="{i}" w:author="Ada" w:date="2026-12-01T10:00:00Z" w:initials="A">{para(run(t))}</w:comment>' for i, t in enumerate(notes)) + "</w:comments>")
    return b.getvalue()


PIC = ('<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="3810000" cy="1524000"/><wp:docPr id="1" name="G"/>'
       '<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">'
       f'<pic:nvPicPr><pic:cNvPr id="1" name="G"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip xmlns:r="{R}" r:embed="rId9"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>'
       '<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3810000" cy="1524000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>')

def letter():
    table = "<w:tbl><w:tblPr/><w:tblGrid>" + '<w:gridCol w:w="2200"/>' * 2 + "</w:tblGrid><w:tr>" + "".join(cell("1F3864", run(t, "<w:b/>" + col("FFFFFF"))) for t in ("Group", "Mean")) + "</w:tr><w:tr>" + "".join(cell("DDEBF7", run(t)) for t in ("Sleep", "12.4")) + "</w:tr></w:tbl>"
    return docx(para(run("Sleep and memory", '<w:b/><w:sz w:val="40"/>' + col("2F5496"))) + para(run("Learning during sleep improved recall in both groups. "), run("marked", '<w:highlight w:val="yellow"/>')) + PIC + table + para(run(" ")), photo())


BIG = '<w:sz w:val="44"/>'


def commented():
    """Two commented words on the first line, then two lines of ordinary text."""
    def noted(i, t): return f'<w:commentRangeStart w:id="{i}"/>{run(t, BIG)}<w:commentRangeEnd w:id="{i}"/><w:r><w:commentReference w:id="{i}"/></w:r>'
    return docx(para(noted(0, "Remember"), run(" and ", BIG), noted(1, "forgetting")) + para(run("Sleep keeps what was learned", BIG)) + para(run("and the rest fades away", BIG)), notes=["The first note", "The second note"])


def light(c):
    f = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    return sum(k * f(v / 255) for k, v in zip((0.2126, 0.7152, 0.0722), c))


def contrast(a, b): return (max(light(a), light(b)) + 0.05) / (min(light(a), light(b)) + 0.05)


with starbase_ui.Session(B, base=os.environ["SBK_BASE"], theme="dark", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
    rq = u.ctx.request

    def upload(base, data):
        r = rq.post(u.base + f"/api/files?name={unique_name(base)}.docx&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
        setup(r.status in (200, 201), "upload " + base, r.status); MINE.append(r.json()["id"]); return r.json()["id"]

    def version(fid):
        d = rq.get(u.base + "/api/files").json(); d = d if isinstance(d, list) else d.get("files", [])
        return next((f["version"] for f in d if f.get("id") == fid), None)

    def exact(fid):
        """Both pictures of the version the server has now are there."""
        v = version(fid); return all(rq.get(u.base + f"/api/files/{fid}/thumb?exact=1&version={v}{q}").status == 200 for q in ("", "&dark=1"))

    def shot(): return Image.open(io.BytesIO(u.pg.screenshot())).convert("RGB")

    def page():
        """The colour in the page's empty top margin."""
        x, y, w, h = u.snapshot("pages")[0]; ox, oy = u.origin()
        return shot().getpixel((int(ox + x + w / 2), int(oy + max(y, 0) + 20)))

    def is_page(c, secs=8): return u.wait_for(lambda: page() == c, secs)
    def docs(fid): u.open(path=f"/docs/?file={fid}&test"); setup(u.wait_for(lambda: u.snapshot("pages"), 30), "the document opens"); time.sleep(2)

    def setting(name=None):
        """View > Page colour in dark mode, and a real click on a choice."""
        u.click_text("menu:View"); time.sleep(1); u.click_text("Page colour in dark mode..."); time.sleep(2)
        if name: u.click_text("settings:page-" + name); time.sleep(1)

    def close(): u.key("Escape"); time.sleep(1)

    def drive(name, colour):
        """Back in Drive: the card has this paper (many pixels of exactly this colour) and the photo as it is."""
        u.open("drive"); ok = False; time.sleep(2)
        # A second browser with the same account is asked once which settings to use.
        try: u.click_text("Keep the ones here")
        except Exception: pass
        for _ in range(20):
            im = shot(); n = dict((c, k) for k, c in im.getcolors(1 << 24)); ok = n.get(colour, 0) > 3000 and n.get(PHOTO, 0) > 300
            if ok: break
            time.sleep(1)
        check(ok, f"{name}: the card in Drive has this paper and the unchanged photo", (n.get(colour, 0), n.get(PHOTO, 0))); u.shot("drive-" + name)

    u.sign_in("ada"); fid = upload("colour", letter()); docs(fid)
    check(is_page(DARK), "dark mode: the page is dark", page())
    setup(u.wait_for(lambda: all(rq.get(u.base + f"/api/files/{fid}/thumb{q}").status == 200 for q in ("", "?dark=1")), 40), "both pictures are made"); time.sleep(1)
    try: setting("colour")
    except Exception as e: check(False, "the setting has a third choice, Colour", e); sys.exit(1)
    # Settings lies over the page: closed to look at it.
    u.shot("settings-cream"); close(); check(is_page(CREAM), "Colour starts with Cream", page())
    setting("midnight"); u.shot("settings-midnight"); close()
    check(is_page(MIDNIGHT), "Midnight: the page has exactly this colour", page()); u.shot("docs-midnight")
    check(u.snapshot("dirty") is False, "the setting does not change the document", u.snapshot("dirty"))
    # Type and select with real keys: this version is the one Drive shows next.
    x, y, w, h = u.snapshot("pages")[0]; ox, oy = u.origin()
    u.click_xy(ox + x + w / 2, oy + y + 90); was = version(fid); u.pg.keyboard.press("Control+Home"); u.pg.keyboard.type("Typed on Midnight "); time.sleep(1)
    check(is_page(MIDNIGHT), "the page stays Midnight while typing", page())
    u.pg.keyboard.press("Shift+Home"); time.sleep(1); u.shot("docs-midnight-selected"); u.pg.keyboard.press("End")
    u.pg.keyboard.press("Control+s"); setup(u.wait_for(lambda: u.snapshot("dirty") is False, 20), "saved")
    check(u.wait_for(lambda: version(fid) != was, 20), "what was typed is saved", (was, version(fid)))
    check(u.wait_for(lambda: exact(fid), 60), "both pictures of the saved version arrive", version(fid))
    check(rq.get(u.base + f"/api/files/{fid}/thumb?exact=1&version=0-0").status == 404, "a picture of another version is refused")
    drive("midnight", MIDNIGHT)
    docs(fid); check(is_page(MIDNIGHT), "Midnight is kept after a reload", page())
    setting("cream"); close(); check(is_page(CREAM), "Cream", page()); u.shot("docs-cream"); time.sleep(3); drive("cream", CREAM)
    # Other colour: Escape closes only the colour window; Choose keeps the colour typed as a hex code.
    docs(fid); setting("other"); u.shot("other-colour"); u.key("Escape"); time.sleep(1)
    try: u.click_text("settings:page-other")
    except Exception as e: check(False, "Escape left Settings open", e)
    time.sleep(1); u.click_text("settings:page-mix-choose"); time.sleep(1); close(); check(is_page(CREAM), "Other colour starts with the colour in use", page())
    # A junk value sent by hand is refused, and the choice stays.
    r = rq.post(u.base + "/api/me/settings", data=json.dumps({"changes": {"docs.page_dark": {"v": "#12345"}}}), headers={"content-type": "application/json"})
    kept = rq.get(u.base + "/api/me/settings").json()["settings"].get("docs.page_dark", {})
    check("#FAF0DC" in json.dumps(kept).upper(), "junk is refused by the server, Cream stays", (r.status, r.text(), kept))
    u.sign_in("bob"); g = upload("colour-bob", letter()); docs(g); check(is_page(DARK), "another account has its own setting: dark", page())
    u.sign_in("ada"); docs(fid); check(is_page(CREAM), "and this account keeps Cream", page())
    setting("white"); close(); check(is_page(WHITE), "White", page()); time.sleep(3); drive("white", WHITE)
    docs(fid); setting("dark"); close(); check(is_page(DARK), "Dark again", page()); time.sleep(3)
    # Commented and selected text can be told from the paper on every kind of paper.
    noted = upload("notes", commented())

    def top(paper):
        """Where the page starts on the screen: left, top."""
        x, y, w, h = u.snapshot("pages")[0]; left = int(u.origin()[0] + x); im = shot()
        return left, next((v for v in range(120, 400) if im.getpixel((left + int(w / 2), v)) == paper), 0)

    def common(paper, least=2500):
        """The colours, but for the paper's and the letters', of at least this many pixels on the page's first three lines."""
        x, y = top(paper); found = []
        for n, c in sorted(shot().crop((x + 60, y + 60, x + 560, y + 215)).getcolors(1 << 24), reverse=True):
            # The screen mixes one colour to two or three that differ by one step.
            near = next((f for f in found if max(abs(a - b) for a, b in zip(f[0], c)) <= 2), None)
            if near: near[1] += n
            else: found.append([c, n])
        return [c for c, n in found if n >= least and c not in (paper, (0, 0, 0), (255, 255, 255))]

    for name, paper in (("cream", CREAM), ("midnight", MIDNIGHT), ("grey", (0x75, 0x75, 0x75)), ("blue", (0x7A, 0x93, 0xF0)), ("white", WHITE), ("dark", DARK)):
        word = name if name in ("white", "dark") else "#%02X%02X%02X" % paper
        r = rq.post(u.base + "/api/me/settings", data=json.dumps({"changes": {"docs.page_dark": {"v": word}}}), headers={"content-type": "application/json"})
        setup(r.status == 200, "the colour is set", r.text()); docs(noted)
        check(is_page(paper), f"{name}: the page", page())
        x, y = top(paper); setup(y > 0, "the page is on the screen")
        # Into the first commented word.
        u.click_xy(x + 110, y + 87); time.sleep(1.5); u.shot("marks-" + name + "-comments")
        fills = common(paper); far = [max(abs(a - b) for a, b in zip(c, d)) for c, d in ([(f, paper) for f in fills] + [tuple(fills)] if len(fills) == 2 else [])]
        check(len(fills) == 2 and min(far) >= 15, f"{name}: a comment and the one in use have two colours of their own", (fills, far))
        # The two lines below it, with real keys.
        for k in ("ArrowDown", "Home", "Shift+ArrowDown", "Shift+End"): u.pg.keyboard.press(k); time.sleep(0.3)
        time.sleep(1); u.shot("marks-" + name + "-selected")
        new = [c for c in common(paper, 8000) if c not in fills]
        check(len(new) == 1, f"{name}: selected text has a colour of its own", (new, common(paper)))
        letters = max(((255, 255, 255), (0, 0, 0)), key=lambda c: contrast(c, paper))
        # The line round it starts at the left end of the last selected line.
        im = shot(); lined = any(all(im.getpixel((x + dx, y + dy)) == letters for dy in range(178, 200)) for dx in range(62, 72))
        check(bool(new) and (contrast(new[0], paper) >= 1.36 or lined), f"{name}: it can be seen", (new and round(contrast(new[0], paper), 2), lined))
        if name == "white": check(new == [(211, 219, 250)], "white: the usual blue", new)
        if name == "dark": check(new == [(75, 83, 114)], "dark: the usual blue", new)
sys.exit(1 if FAILS else 0)
