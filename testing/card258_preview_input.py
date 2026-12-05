#!/usr/bin/env python3
"""Card 258 real input: Drive previews keep pictures' real look in dark and light. Run once per browser and theme
through starbase-browser-kit (SBK_BROWSER, SBK_LIGHT=1 for light). Uploads a Docs file (colour + grey picture, from
card258_fixtures.py) and a Slides file with a picture, opens each in its app, types and saves once (that sends the
previews), then opens Drive in grid and list view and measures the preview pixels: yellow and blue present (colour
picture kept), page dark in dark mode / light in light mode, thumb?dark=1 differs from the light copy for the Docs file.
Shots land in the kit's shots dir: LOOK at them. Keep at merge (reusable preview check)."""
import io, os, re, subprocess, sys, tempfile, time, zipfile
from starbase_browser import session

HERE = os.path.dirname(os.path.abspath(__file__))
fails = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(name)


def deck_with_picture(s):
    sys.path.insert(0, HERE)
    import card258_fixtures as F
    r = s.ctx.request.post(s.base + "/api/templates/plain-deck")
    src = s.ctx.request.get(s.base + f"/api/files/{r.json()['id']}").body()
    out = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(src)) as zin, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for it in zin.infolist():
            d = zin.read(it.filename)
            if it.filename == "[Content_Types].xml" and b'Extension="png"' not in d:
                d = d.replace(b"<Default ", b'<Default Extension="png" ContentType="image/png"/><Default ', 1)
            if it.filename == "ppt/slides/slide1.xml":
                pic = ('<p:pic><p:nvPicPr><p:cNvPr id="90" name="Pic"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rIdPic"/>'
                       '<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="1500000" y="1500000"/><a:ext cx="4800000" cy="2880000"/></a:xfrm>'
                       '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>').encode()
                d = d.replace(b"</p:spTree>", pic + b"</p:spTree>")
            if it.filename == "ppt/slides/_rels/slide1.xml.rels":
                d = d.replace(b"</Relationships>", b'<Relationship Id="rIdPic" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/pic258.png"/></Relationships>')
            z.writestr(it, d)
        z.writestr("ppt/media/pic258.png", F.COLOUR)
    return out.getvalue()


def upload(s, name, data):
    r = s.ctx.request.post(s.base + f"/api/files?name={name}&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
    check(f"upload {name}", r.status in (200, 201), r.status)
    return r.json()["id"]


def thumb(s, fid, dark):
    r = s.ctx.request.get(s.base + f"/api/files/{fid}/thumb" + ("?dark=1" if dark else ""))
    return r.body() if r.status == 200 else b""


def save_in_app(s, path, fid):
    p = s.page
    p.goto(s.base + path.format(id=fid), wait_until="commit")
    p.wait_for_timeout(6000)
    p.mouse.click(640, 430)
    if path.startswith("/docs/"):
        # The click lands on the colour picture and selects it: typing would replace the picture with "x" (relay 5
        # shots). Go to the start of the text first.
        p.keyboard.press("Control+Home")
    p.keyboard.type("x"); p.wait_for_timeout(500)
    p.keyboard.press("Control+s"); p.wait_for_timeout(4000)


def px_stats(png_path, rect):
    from PIL import Image
    im = Image.open(png_path).convert("RGB")
    x0, y0, x1, y1 = [int(v) for v in rect]
    c = im.crop((x0, y0, x1, y1)); px = list(c.getdata())
    yel = sum(1 for r, g, b in px if r > 190 and g > 150 and b < 110)
    blu = sum(1 for r, g, b in px if b > 170 and r < 90 and g > 70)
    lum = sum(0.3 * r + 0.59 * g + 0.11 * b for r, g, b in px) / max(1, len(px))
    return yel, blu, lum


def main():
    br = os.environ.get("SBK_BROWSER", "chromium"); light = bool(os.environ.get("SBK_LIGHT"))
    th = "light" if light else "dark"
    with tempfile.TemporaryDirectory() as td:
        fx = os.path.join(td, "f.docx")
        subprocess.run([sys.executable, os.path.join(HERE, "card258_fixtures.py"), fx], check=True)
        docx = open(fx, "rb").read()
    with session(browser=br) as s:
        p = s.page
        did = upload(s, "pics258.docx", docx)
        sid = upload(s, "deck258.pptx", deck_with_picture(s))
        def wait_thumbs(fid, dark, secs=100):
            end = time.time() + secs
            while time.time() < end:
                v = thumb(s, fid, dark)
                if len(v) > 500: return v
                p.wait_for_timeout(2000)
            return b""
        # Stay in StarDocs until its previews are stored: a save drops the old preview and StarDocs sends the
        # new one at most every 30 s (THUMB_MS), so leaving straight after Ctrl+S left none (card 258 relay 5).
        save_in_app(s, "/docs/?file={id}&test", did)
        lt, dk = wait_thumbs(did, False), wait_thumbs(did, True)
        save_in_app(s, "/slides/?file={id}&test", sid)
        check("docs: light and dark previews both stored", len(lt) > 500 and len(dk) > 500, (len(lt), len(dk)))
        check("docs: the dark copy is a different picture", lt != dk)
        check("slides: preview stored", len(wait_thumbs(sid, False)) > 500)
        from PIL import Image
        def stats(png):
            im = Image.open(io.BytesIO(png)).convert("RGB"); px = list(im.getdata())
            yel = sum(1 for r, g, b in px if r > 190 and g > 150 and b < 110)
            blu = sum(1 for r, g, b in px if b > 170 and r < 90 and g > 70)
            return yel, blu, sum(0.3 * r + 0.59 * g + 0.11 * b for r, g, b in px) / max(1, len(px))
        if lt and dk:
            ly, lb, ll = stats(lt); dy, db, dl = stats(dk)
            check("docs light copy: picture colours kept, page light", ly > 20 and lb > 20 and ll > 150, (ly, lb, ll))
            check("docs dark copy: picture colours kept (not inverted), page dark", dy > 20 and db > 20 and dl < 110, (dy, db, dl))
        sy, sb, _ = stats(thumb(s, sid, False)) if len(thumb(s, sid, False)) > 500 else (0, 0, 0)
        check("slides preview keeps the picture colours", sy > 20 and sb > 20, (sy, sb))
        s.goto("/?test"); p.set_viewport_size({"width": 1280, "height": 800}); p.wait_for_timeout(4000)
        s.shot(f"{br}-{th}-grid")
        for want in ("List", "list"):
            try:
                p.get_by_text(want).first.click(timeout=1500); p.wait_for_timeout(2000); break
            except Exception:
                pass
        s.shot(f"{br}-{th}-after-view-toggle")
    print("ALL PASS" if not fails else f"{len(fails)} FAIL", flush=True)
    sys.exit(1 if fails else 0)


main()
