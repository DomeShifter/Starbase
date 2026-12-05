#!/usr/bin/env python3
"""Card 258 fixture: a .docx with a colour picture AND a black-and-white (grey) picture, stdlib only.
Usage: card258_fixtures.py OUT.docx. Upload with seed-style POST api/files?as_is=1, open it in StarDocs and
save once (StarDocs sends the light and dark previews after a save), then check Drive's grid and list
previews in dark and light: both pictures must look as they really are, only the page and text go dark.
Keep at merge (reusable fixture for preview checks)."""
import struct, sys, zipfile, zlib


def png(w, h, px):
    raw = b"".join(b"\0" + bytes(c for x in range(w) for c in px(x, y)) for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


COLOUR = png(200, 120, lambda x, y: (230, 190, 40) if x < 100 else (40, 110, 220))
# Grey photo: dark on the left to light on the right (a flipped copy would be light on the left).
GREY = png(200, 120, lambda x, y: (20 + x, 20 + x, 20 + x))

W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"'


def pic(n, rid):
    cx, cy = 200 * 9525 * 2, 120 * 9525 * 2
    return (f'<w:p><w:r><w:drawing><wp:inline><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{n}" name="p{n}"/>'
            f'<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic>'
            f'<pic:nvPicPr><pic:cNvPr id="{n}" name="p{n}.png"/><pic:cNvPicPr/></pic:nvPicPr>'
            f'<pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>'
            f'<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>'
            f'</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>')


def text(t):
    return f'<w:p><w:r><w:t>{t}</w:t></w:r></w:p>'


def docx(path):
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    body = text("Card 258 colour picture:") + pic(1, "rIdC") + text("Black and white picture:") + pic(2, "rIdG")
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                   '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>'
                   '<Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
        z.writestr("_rels/.rels", f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                   f'<Relationship Id="rId1" Type="{rel}/officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/_rels/document.xml.rels", f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                   f'<Relationship Id="rIdC" Type="{rel}/image" Target="media/colour.png"/><Relationship Id="rIdG" Type="{rel}/image" Target="media/grey.png"/></Relationships>')
        z.writestr("word/document.xml", f'<?xml version="1.0" encoding="UTF-8"?><w:document {W}><w:body>{body}</w:body></w:document>')
        z.writestr("word/media/colour.png", COLOUR)
        z.writestr("word/media/grey.png", GREY)


if __name__ == "__main__":
    docx(sys.argv[1] if len(sys.argv) > 1 else "Pictures-258.docx")
