#!/usr/bin/env python3
"""Card 625, real input: a PDF or a print asked for before the colour emoji font has come. File > Download > PDF and
Ctrl+P > Print are clicked for real; the font's answer is held, refused or cut off on the way.
 late     it says "Preparing", makes nothing, and then makes one PDF, in colour
 first    the same, asked for in the first second the document is there
 never    after ten seconds one PDF in black and white, and the bar says so
 404      the same at once; the font found later: the page turns to colour by itself
 offline  the font can't be reached; back again: the next download is in colour, and nothing is said
 plain    a document without emoji: no fetch, no word about preparing, one PDF
 public   the public page: black and white while the font can't be had, colour once it can
Colour is read from the PDF's own drawing orders, and from pixels on the page (the document's text is black).
Kit form, one browser per run (SBK_BASE / SBK_BROWSER). --only late,plain runs some."""
import io, json, os, re, sys, time, zipfile, zlib

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
PRINT = (200, 150)  # its first button: the Print page is the engine's canvas and has no named targets
EMOJI = ["Summer party 🎉 plan 🇫🇷", "Faces 😀 😂 🥰 and hands 👍🏽 👋🏿", "Keys 1️⃣ and families 👨‍👩‍👧‍👦"]
PLAIN = ["Summer party plan", "Faces and hands", "Signs © ™ → 1 2 3 # *."]
HOOKS = """(() => { window.showSaveFilePicker = undefined; window.__pdfs = [];
  const make = URL.createObjectURL.bind(URL);
  URL.createObjectURL = b => { if (b && b.size) b.arrayBuffer().then(a => { const u = new Uint8Array(a);
    if (u[0] == 37 && u[1] == 80 && u[2] == 68) { let s = ''; for (let i = 0; i < u.length; i += 8192) s += String.fromCharCode(...u.subarray(i, i + 8192)); window.__pdfs.push(btoa(s)); } });
    return make(b); }; })()"""


def word_file(lines):
    body = "".join(f"<w:p><w:r><w:rPr><w:sz w:val=\"40\"/></w:rPr><w:t>{t}</w:t></w:r></w:p>" for t in lines)
    ct = "application/vnd.openxmlformats"
    parts = {
        "[Content_Types].xml": f'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="{ct}-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{ct}-officedocument.wordprocessingml.document.main+xml"/></Types>',
        "_rels/.rels": '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'<w:document {W}><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134"/></w:sectPr></w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for n, t in parts.items():
            z.writestr(n, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + t)
    return out.getvalue()


def colours(pdf):
    """How many fills in the PDF have a colour (not black, white or grey)."""
    n = 0
    for m in re.finditer(rb"stream\r?\n", pdf):
        try: d = zlib.decompressobj().decompress(pdf[m.end():])
        except zlib.error: continue
        for c in re.finditer(rb"([\d.]+) ([\d.]+) ([\d.]+) (?:rg|scn|sc)\b", d):
            v = [float(x) for x in c.groups()]
            n += max(v) - min(v) > 0.1
    return n


def main():
    br, res = os.environ.get("SBK_BROWSER", "chromium"), {}
    only = sys.argv[sys.argv.index("--only") + 1].split(",") if "--only" in sys.argv else None
    font = {"mode": "ok", "asks": 0, "held": []}

    def rec(k, v, d=""):
        res[k] = bool(v); print(f"  {'ok ' if v else 'BAD'} {k} {d}", flush=True)

    def route(r):
        font["asks"] += 1
        m = font["mode"]
        if m == "404": r.fulfill(status=404, body="no")
        elif m == "offline": r.abort()
        elif m == "hold": font["held"].append(r)
        else: r.continue_()

    def release():
        font["mode"] = "ok"
        for r in font["held"]: r.continue_()
        font["held"] = []

    with Session(br, base=os.environ["SBK_BASE"], outdir="shots", theme="light" if os.environ.get("SBK_LIGHT") else "dark") as s:
        s.sign_in(); s.ctx.add_init_script(HOOKS); s.ctx.route("**/emoji/*.ttf", route)
        ids = {}
        for k, t in (("emoji", EMOJI), ("plain", PLAIN)):
            r = s.ctx.request.post(f"{s.base}/api/files?name={s.unique('c625-' + k)}.docx&folder=ada&as_is=1", data=word_file(t), headers={"content-type": "application/octet-stream"})
            s.need(r.status in (200, 201), "document made", r.status); ids[k] = r.json()["id"]
        bar = lambda: ((s.snapshot("bar") or {}).get("text") or "")  # noqa: E731
        made = lambda: s.pg.evaluate("window.__pdfs.length")  # noqa: E731

        def show(mode, doc="emoji", settle=4000):
            font.update(mode=mode, asks=0, held=[])
            s.open("docs", path=f"/docs/?file={ids[doc]}&test")
            s.need(s.wait_for(lambda: "Summer party" in (s.snapshot("text") or ""), 60, 0.1), "opened")
            if settle: s.pg.wait_for_timeout(settle)

        def ask(how):
            if how == "print":
                s.key("ctrl+p", settle=1.2)
                s.need(s.wait_for(lambda: s.snapshot("shell.filePage") == "print", 8), "Print is open")
                s.click_xy(*PRINT, settle=0)
            else:
                s.click_text("menu:File", settle=0.6); s.click_text("Download", settle=0.6); s.click_text("PDF document (.pdf)", settle=0)
            return time.time()

        def watch(t0, secs, tag, until_made=True, after=None):
            """Looks at the bar and at what is made, for `secs`. `after`: seconds until the font is let go."""
            bars, at = [], None
            while time.time() - t0 < secs:
                b = bar()
                if b and (not bars or bars[-1] != b):
                    bars.append(b); s.shot(f"{br}-{tag}-bar{len(bars)}")
                if after and time.time() - t0 > after:
                    if made(): rec(f"{tag}: nothing is made before the font is there", False); 
                    after = None; release()
                if at is None and made(): at = time.time() - t0
                if until_made and at is not None and time.time() - t0 > at + 1.5: break
                s.pg.wait_for_timeout(150)
            n = made(); pdf = b""
            if n:
                import base64
                pdf = base64.b64decode(s.pg.evaluate("window.__pdfs[window.__pdfs.length - 1]"))
                open(f"shots/{br}-{tag}.pdf", "wb").write(pdf)
            s.shot(f"{br}-{tag}-end")
            print(f"  {tag}: {n} PDF at {at and round(at, 1)} s, {colours(pdf)} coloured fills, bar {bars}", flush=True)
            return n, at, colours(pdf), bars

        def want(name): return only is None or name in only

        for how in ("pdf", "print"):
            word = "Preparing the PDF…" if how == "pdf" else "Preparing to print…"
            for case in ("late", "first"):
                if not want(case): continue
                tag = f"{case}-{how}"
                show("hold", settle=4000 if case == "late" else 0)
                n, at, c, bars = watch(ask(how), 20, tag, after=4)
                s.need(font["asks"], "the font was asked for")
                rec(f"{tag}: it says that it is preparing", word in bars, bars)
                rec(f"{tag}: one PDF, made when the font came", n == 1 and at and at >= 4, (n, at))
                rec(f"{tag}: it is in colour", c > 20, c)
                rec(f"{tag}: nothing is left in the bar", "Preparing" not in bar() and "black and white" not in bar(), bar())
            if want("never"):
                show("hold")
                n, at, c, bars = watch(ask(how), 20, f"never-{how}")
                rec(f"never-{how}: one PDF after ten seconds", n == 1 and at and 9 < at < 14, (n, at))
                rec(f"never-{how}: black and white, and it says so", c == 0 and any("black and white" in b for b in bars), (c, bars))
                release()
            for mode in ("404", "offline"):
                if not want(mode): continue
                tag = f"{mode}-{how}"
                show(mode)
                n, at, c, bars = watch(ask(how), 20, tag)
                rec(f"{tag}: one PDF, soon", n == 1 and at and at < 6, (n, at))
                rec(f"{tag}: black and white, and it says so", c == 0 and any("black and white" in b for b in bars), (c, bars))
                if how == "print": s.key("Escape", settle=1)
                font["mode"], before = "ok", font["asks"]
                if mode == "404":
                    rec(f"{tag}: the font is asked for again by itself", s.wait_for(lambda: font["asks"] > before, 45), font["asks"])
                    s.pg.wait_for_timeout(4000); s.shot(f"{br}-{tag}-found")
                    continue
                s.pg.evaluate("window.__pdfs = []")
                n, at, c, bars = watch(ask(how), 20, f"{tag}-back")
                rec(f"{tag}: back again, the next one is in colour and nothing is said", n == 1 and c > 20 and not any("black and white" in b for b in bars), (n, c, bars))
            if want("plain"):
                tag = f"plain-{how}"
                show("hold", "plain")
                n, at, c, bars = watch(ask(how), 20, tag)
                rec(f"{tag}: one PDF at once, no word of preparing", n == 1 and at and at < 4 and not any("Preparing" in b for b in bars), (n, at, bars))
                rec(f"{tag}: the font isn't fetched", font["asks"] == 0, font["asks"])

        if want("public"):
            from PIL import Image
            r = s.ctx.request.post(f"{s.base}/api/files/{ids['emoji']}/sharing", data=json.dumps({"public": {"on": True}}), headers={"content-type": "application/json"}); j = r.json()
            tok = (j.get("public") or {}).get("token") or j.get("token"); s.need(tok, "a public link", j)

            def coloured_pixels(tag):
                s.shot(f"{br}-public-{tag}")
                im = Image.open(f"shots/{br}-public-{tag}.png").convert("RGB"); w, h = im.size
                px = im.crop((w // 5, h // 5, w * 4 // 5, h * 3 // 4)).getdata()
                return sum(max(p) - min(p) > 70 for p in px)
            font.update(mode="404", asks=0, held=[])
            s.pg.goto(f"{s.base}/api/public/{tok}", wait_until="commit")
            s.need(s.wait_for(lambda: font["asks"], 60), "the font was asked for"); s.pg.wait_for_timeout(3000)
            a = coloured_pixels("without")
            font["mode"], before = "ok", font["asks"]
            again = s.wait_for(lambda: font["asks"] > before, 45); s.pg.wait_for_timeout(4000)
            b = coloured_pixels("found")
            rec("public: black and white without the font, colour once it is found", a < 50 and again and b > 500, (a, b))
            s.key("ctrl+p", settle=3); print("  public, Ctrl+P: PDFs", made(), flush=True); s.shot(f"{br}-public-ctrl-p")
    bad = [k for k, v in res.items() if not v]
    print(f"{'PASS' if res and not bad else 'FAIL'} [{br}] {len(res) - len(bad)}/{len(res)} {bad}", flush=True)
    return 0 if res and not bad else 1


if __name__ == "__main__":
    sys.exit(main())
