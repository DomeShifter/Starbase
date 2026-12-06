#!/usr/bin/env python3
"""Card 283 real-input check: Docs font box and font menu (Word and Google fonts, real mouse + keys).

Seeds two .docx files (stdlib zipfile, made-up text): one in Calibri + Times New Roman, one with the same
text in Carlito (the look-alike). Opens the first, clicks into the page and types, checks the font box names
"Calibri", opens the menu with a real click, checks the Word and Google fonts are listed and weights are not,
scrolls the menu with the wheel, picks Lato, checks the box. Then the second file must lay out to the same
number of pages (same letter widths). Run on the build box inside xvfb-run, starbase_ui.py beside it:
    python3 docs-fonts-input.py <chromium|firefox> <test server number> [dark] [width]
"""
import io
import json
import sys
import time
import zipfile

from starbase_ui import Session

PARA = "The quick brown fox jumps over the lazy dog while seven quiet harbour lights drift across the water. "
NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'


def run_xml(text, font):
    return f'<w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}"/><w:sz w:val="24"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>'


def make_docx(font, tail_font):
    paras = "".join(f"<w:p>{run_xml(PARA * 6, font)}</w:p>" for _ in range(40))
    paras += f"<w:p>{run_xml('Closing line in another font.', tail_font)}</w:p>"
    body = f"<w:body>{paras}<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr></w:body>"
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
        z.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/document.xml", f'<?xml version="1.0" encoding="UTF-8"?><w:document {NS}>{body}</w:document>')
    return buf.getvalue()


def upload(s, name, data):
    r = s.ctx.request.post(s.base + f"/api/files?name={name}&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
    assert r.status in (200, 201), f"upload {name}: {r.status}"
    return r.json()["id"]


def toolbar(s):
    sh = s.snapshot().get("shell") or {}
    return dict(sh.get("toolbar") or {}, fontMenu=sh.get("fontMenu") or [])


def open_doc(s, fid):
    s.pg.goto(s.base + f"/docs/?file={fid}&test", wait_until="commit")
    s.pg.wait_for_timeout(7000)
    s.click_xy(640, 430)


def pages(s):
    v = s.hook("view.state")
    keys = [k for k in v if "page" in k.lower() and isinstance(v[k], int)]
    return {k: v[k] for k in keys}


def main():
    args = [a for a in sys.argv[1:] if a != "--remote"]
    browser, testn = args[0], int(args[1])
    dark = "dark" in args[2:]
    width = next((int(a) for a in args[2:] if a.isdigit()), 1280)
    res = {"browser": browser, "dark": dark, "width": width}
    with Session(browser, testn=testn, theme=("dark" if dark else "light")) as s:
        s.sign_in("ada")
        s.pg.set_viewport_size({"width": width, "height": 800})
        a = upload(s, s.unique("Calibri-test") + ".docx", make_docx("Calibri", "Times New Roman"))
        b = upload(s, s.unique("Carlito-test") + ".docx", make_docx("Carlito", "Tinos"))
        webreq = []
        s.pg.on("request", lambda r: webreq.append(r.url) if "/fonts/web/" in r.url or "/web/" in r.url and r.url.endswith(".ttf") else None)
        open_doc(s, a)
        time.sleep(2)
        s.ensure_theme(dark)
        res["web_font_requests_at_start"] = list(webreq)
        extra = [u for u in webreq if "/Tinos-" not in u]  # Tinos = the document's own Times New Roman tail; anything else is a font nobody asked for
        assert not extra, f"font files fetched at start that the document does not use: {extra}"
        # SMOKE: click into the page, type, wheel-scroll the page.
        s.key("ctrl+Home")
        s.pg.keyboard.type("Hello ")
        s.pg.mouse.wheel(0, 600)
        time.sleep(1)
        s.key("ctrl+Home")
        time.sleep(1)
        res["box"] = toolbar(s).get("font")
        assert res["box"] == "Calibri", f"box names {res['box']!r}, not Calibri; snapshot keys {list(s.snapshot())[:20]} toolbar {toolbar(s)}"
        res["pages_calibri"] = pages(s)
        # Open the font menu with a real click.
        s.click_xy(*font_box_xy(s))
        s.need_text("font:Lato", 10)
        menu = toolbar(s).get("fontMenu") or []
        res["menu"] = menu
        for want in ["Calibri", "Times New Roman", "Arial", "Cambria", "Courier New", "Georgia", "Lato", "Open Sans", "Merriweather", "Montserrat", "Roboto Slab", "Playfair Display", "Noto Serif"]:
            assert want in menu, f"{want} not in the menu {menu}"
        for gone in ["Inter Medium", "Inter SemiBold", "Noto Emoji", "Carlito"]:
            assert gone not in menu, f"{gone} should not be listed"
        s.shot(f"{browser}-fonts-menu-{width}-{'dark' if dark else 'light'}")
        s.pg.mouse.wheel(0, 300)
        time.sleep(0.5)
        s.click("font:Lato", expect=None)
        time.sleep(3)
        res["box_after_pick"] = toolbar(s).get("font")
        # The box names the font even when it is not Lato's neighbour: Lato was fetched on demand.
        assert res["box_after_pick"] == "Lato", res
        open_doc(s, b)
        res["pages_carlito"] = pages(s)
        assert res["pages_calibri"] == res["pages_carlito"] and res["pages_calibri"], res
        # A document whose font Starbase does not have: the box still names it, and the menu says so.
        c = upload(s, s.unique("Unknown-font") + ".docx", make_docx("Zephyr Quill", "Zephyr Quill"))
        open_doc(s, c)
        s.key("ctrl+Home")
        time.sleep(1)
        res["box_unknown"] = toolbar(s).get("font")
        assert res["box_unknown"] == "Zephyr Quill", f"box shows {res['box_unknown']!r}, not the document's font"
        s.click_xy(*font_box_xy(s))
        s.need_text("font:document", 10)
        print("RESULT " + json.dumps(res), flush=True)


def font_box_xy(s):
    t = (s.snapshot("targets") or s.snapshot().get("shell", {}).get("targets") or {})
    box = t.get("toolbar:font") or t.get("font")
    assert box, f"no font box target in {[k for k in t if len(k) < 30][:25]}"
    return (box["x"] + box["w"] / 2, box["y"] + box["h"] / 2) if isinstance(box, dict) else (box[0], box[1])


if __name__ == "__main__":
    main()
