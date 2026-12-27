#!/usr/bin/env python3
"""Card 568: Docs' Styles panel with real clicks and keys, Chromium + Firefox, light + dark, 1200 px wide.
A Word file from another language (own style ids) with three headings changed by hand and two that weren't, one of
them in a table. The three ways in, Show and typing there, one Make it match, all of them, Ctrl+Z back, the saved file
and a reload; grey while Suggesting; a viewer has only Show; a comment begun under an open panel; a long document (how long counting takes per frame).
Pictures: styles-<what>-<browser>-<theme>.png.
Run: card568-docs-styles-panel-input.py --testn N [--browsers chromium]"""
import io, json, os, re, sys, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS, THEMES = ["chromium", "firefox"], ["light", "dark"]
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
PKG = "http://schemas.openxmlformats.org/package/2006/"
REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/"
WML = "application/vnd.openxmlformats-officedocument.wordprocessingml."


def arg(name, default=None):
    a = sys.argv[1:]
    return a[a.index(name) + 1] if name in a else default


def para(text, style=None, ppr="", rpr=""):
    s = f'<w:pStyle w:val="{style}"/>' if style else ""
    return f'<w:p><w:pPr>{s}{ppr}</w:pPr><w:r><w:rPr>{rpr}</w:rPr><w:t>{text}</w:t></w:r></w:p>'


def docx(body):
    def style(i, name, rpr):
        return (f'<w:style w:type="paragraph" w:styleId="{i}"><w:name w:val="{name}"/><w:basedOn w:val="Standard"/><w:next w:val="Standard"/>'
                f'<w:qFormat/><w:rPr>{rpr}</w:rPr></w:style>')
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", f'<?xml version="1.0"?><Types xmlns="{PKG}content-types"><Default Extension="rels" ContentType='
                   f'"application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="{WML}document.main+xml"/>'
                   f'<Override PartName="/word/styles.xml" ContentType="{WML}styles+xml"/></Types>')
        z.writestr("_rels/.rels", f'<?xml version="1.0"?><Relationships xmlns="{PKG}relationships"><Relationship Id="rId1" Type="{REL}officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/_rels/document.xml.rels", f'<?xml version="1.0"?><Relationships xmlns="{PKG}relationships"><Relationship Id="rId1" Type="{REL}styles" Target="styles.xml"/></Relationships>')
        z.writestr("word/styles.xml", f'<?xml version="1.0"?><w:styles {W}><w:style w:type="paragraph" w:default="1" w:styleId="Standard"><w:name w:val="Normal"/></w:style>'
                   + style("berschrift1", "heading 1", '<w:b/><w:color w:val="1F3864"/><w:sz w:val="32"/>')
                   + style("berschrift2", "heading 2", '<w:color w:val="2F5496"/><w:sz w:val="26"/>') + "</w:styles>")
        z.writestr("word/document.xml", f'<?xml version="1.0"?><w:document {W}><w:body>{body}</w:body></w:document>')
    return b.getvalue()


CELL = '<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr/>%s</w:tc></w:tr></w:tbl>'
SHORT = (para("Getting started", "berschrift1", '<w:jc w:val="center"/>', '<w:color w:val="FF0000"/><w:sz w:val="40"/>') + para("Some text here.")
         + para("What to bring", "berschrift1") + para("On the day", "berschrift2", "", "<w:i/>") + para("More text.")
         + CELL % para("In a table", "berschrift2", "", '<w:rFonts w:ascii="Arial" w:hAnsi="Arial"/>') + para("Afterwards", "berschrift2") + para("The end."))
LONG = "".join(para(f"Chapter {i}", "berschrift1", "", '<w:color w:val="FF0000"/>' if i % 50 == 0 else "") + para("A line of text for this chapter. " * 3) * 9 for i in range(2000))


def one(br, theme, base, testn):
    bad = []
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        tag = f"{br}-{theme}"

        def check(name, ok, detail=""):
            print(("PASS " if ok else "FAIL ") + f"[{tag}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
            if not ok: bad.append(name)

        def targets(): return s.snapshot("targets") or {}

        def at(name):
            t = s.wait_for(lambda: targets().get(name), 10)
            s.need(t, f"target {name}")
            return t

        def click(name): s.click_xy(*at(name), name=name)
        def panel(): return s.snapshot("shell.styles") or {}
        def fresh(): return (panel().get("list") or {}).get("fresh")

        def summary():
            s.wait_for(fresh, 10)
            return (panel().get("list") or {}).get("summary")

        def says(name, want):
            got = s.wait_for(lambda: summary() == want and want, 10) or summary()
            check(name, got == want, got)

        def shot(name):
            s.pg.mouse.move(400, 850); s.pg.wait_for_timeout(600)
            s.pg.screenshot(path=f"shots/styles-{name}-{tag}.png")

        def upload(what, body):
            name = s.unique(f"{what}-{tag}") + ".docx"
            r = s.ctx.request.post(s.base + f"/api/files?name={name}&folder=ada&as_is=1", data=docx(body), headers={"content-type": "application/octet-stream"})
            s.need(r.ok, "upload", r.status)
            return [f["id"] for f in s.ctx.request.get(s.base + "/api/files").json()["files"] if f["name"] == name][0]

        def load(fid, word):
            s.open("docs", path=f"/docs/?file={fid}&test")
            s.need(s.wait_for(lambda: word in (s.snapshot("text") or ""), 60), "the document is open")
            s.pg.wait_for_timeout(1000)

        def file_xml(fid):
            s.need(s.wait_for(lambda: s.snapshot("shell.saveIcon") == "saved", 60), "the document is saved")
            return zipfile.ZipFile(io.BytesIO(s.ctx.request.get(s.base + f"/api/files/{fid}").body())).read("word/document.xml").decode()

        def heading(fid, text):
            """The saved heading's own XML."""
            return next((p for p in re.findall(r"<w:p[ >].*?</w:p>", file_xml(fid), re.S) if text in p), "")

        s.sign_in("ada"); s.pg.set_viewport_size({"width": 1200, "height": 900})
        fid = upload("styles", SHORT); load(fid, "The end.")

        click("menu:Format"); click("Paragraph styles")
        if not s.wait_for(lambda: "Styles" in targets(), 5):
            check("Format > Paragraph styles has Styles", False, "no such row"); return len(bad)
        click("Styles")
        says("Format > Paragraph styles > Styles opens the panel", "3 of 5 look different from their style")
        why = [r["why"] for r in panel()["list"]["rows"]]
        check("each heading says what differs", why == ["Size 20, red, centred", "Italic", "Font Arial"], why)
        shot("open")
        x = [targets()[f"styles:show{n}"][0] for n in range(3)]
        check("the rows stand straight under each other", max(x) - min(x) < 1, x)
        click("styles:close"); check("the cross shuts it", not panel().get("open"), panel())
        click("toolbar:style"); click("Styles")
        says("the toolbar's style menu opens it too", "3 of 5 look different from their style")
        click("styles:close")
        click("menu:Format"); click("Paragraph styles"); click("Options"); click("Save as my default styles"); s.pg.wait_for_timeout(500)
        shot("saved")
        click("share: undo")
        says("Show on the message after saving opens it", "3 of 5 look different from their style")

        click("styles:show1"); s.pg.keyboard.type("!", delay=40)
        check("Show goes to the heading, and typing goes behind it", s.wait_for(lambda: "On the day!" in (s.snapshot("text") or ""), 5), s.snapshot("text"))
        s.pg.keyboard.press("Control+z"); s.wait_for(fresh, 5)

        x, y = at("styles:match0"); s.pg.mouse.move(x, y); s.pg.wait_for_timeout(300); s.pg.mouse.dblclick(x, y); s.pg.wait_for_timeout(500)
        says("Make it match, with a double click: only one less", "2 of 5 look different from their style")
        x = heading(fid, "Getting started")
        check("the saved heading has its style and nothing by hand", "berschrift1" in x and not re.search(r"<w:(jc|sz|color)\b", x), x)
        s.pg.keyboard.press("Control+z")
        says("one Ctrl+Z puts it back", "3 of 5 look different from their style")
        x = heading(fid, "Getting started")
        check("size, colour and centring are back in the file", all(t in x for t in ('w:val="40"', "FF0000", 'w:val="center"')), x)

        click("mode:dropdown"); click("mode:Suggesting"); s.pg.wait_for_timeout(500)
        shot("suggesting")
        click("styles:match0"); click("styles:all")
        says("nothing changes while Suggesting", "3 of 5 look different from their style")
        click("mode:dropdown"); click("mode:Editing"); s.pg.wait_for_timeout(500)

        click("styles:all")
        says("Make all 3 match", "All 5 look like their style"); shot("all-match")
        s.pg.keyboard.press("Control+z")
        says("one Ctrl+Z puts all three back", "3 of 5 look different from their style")
        click("styles:all"); says("and again", "All 5 look like their style")
        file_xml(fid); load(fid, "The end.")
        click("toolbar:style"); click("Styles")
        says("after a reload they still match", "All 5 look like their style")

        # A comment begun under an open panel: its words must arrive in the file (they were lost).
        fid = upload("comment", SHORT); load(fid, "The end.")

        def comments():
            with zipfile.ZipFile(io.BytesIO(s.ctx.request.get(s.base + f"/api/files/{fid}").body())) as z:
                return z.read("word/comments.xml").decode() if "word/comments.xml" in z.namelist() else ""

        def is_open(what): return bool((s.snapshot(f"shell.{what.lower()}") or {}).get("open"))

        for what, ways in (("Styles", ["toolbar:style", "Styles"]), ("Spelling", ["menu:Tools", "Spelling and grammar"])):
            for way in ways: click(way)
            check(f"{what} is open before the comment", s.wait_for(lambda: is_open(what), 8), s.snapshot(f"shell.{what.lower()}"))
            words = f"Words under {what}"
            click("menu:Insert"); click("Comment"); s.pg.wait_for_timeout(800)
            check(f"a comment begun shuts {what}", not is_open(what))
            s.pg.keyboard.type(words, delay=40)
            shot(f"comment-{what}")
            check(f"the comment's words don't go into the page with {what} open", words not in (s.snapshot("text") or ""), s.snapshot("text"))
            check(f"a comment begun with {what} open is in the file with its words", s.wait_for(lambda: words in comments(), 30), comments()[-300:])

        fid = upload("viewed", SHORT)
        r = s.ctx.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": "view"}, "link": "none"}), headers={"content-type": "application/json"})
        s.need(r.ok, "shared with bob", r.status)
        if theme == "light":
            long = upload("long", LONG); load(long, "Chapter 0")
            click("toolbar:style"); click("Styles")
            s.need(s.wait_for(fresh, 60), "the long document is counted")
            p = panel()
            check("a long document: 40 of 2000", p["list"]["summary"] == "40 of 2000 look different from their style", p["list"]["summary"])
            print(f"SPEED [{tag}] 20,000 paragraphs: {p['countFrames']} frames, longest {p['countMs']:.1f} ms", flush=True)
            shot("long")
        s.sign_in("bob"); load(fid, "The end.")
        click("menu:Format"); click("Paragraph styles"); click("Styles")
        says("a viewer sees the same list", "3 of 5 look different from their style")
        names = [n for n in targets() if n.startswith("styles:")]
        check("a viewer has Show and nothing that changes", "styles:show0" in names and not [n for n in names if "match" in n or "all" in n], names)
        shot("viewer")
    return len(bad)


def run(base, testn):
    fails = 0
    for br in (arg("--browsers") or ",".join(BROWSERS)).split(","):
        for theme in THEMES:
            fails += one(br, theme, base, testn)
    print("ALL PASS" if not fails else f"{fails} FAILED", flush=True)
    return fails


if __name__ == "__main__":
    if "--remote" not in sys.argv:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-briefs/s568a/shots"))
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/card568", pyname="card568_input.py", shots_to=out))
    n = arg("--testn")
    sys.exit(1 if run(arg("--base"), int(n) if n else None) else 0)
