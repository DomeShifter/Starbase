#!/usr/bin/env python3
"""Card 690: a spreadsheet from outside keeps its first version, "Original, as uploaded". Real input, plain http.
An Excel file is uploaded with New > Upload file in Drive and opened in Sheets; A1 is changed twice. Version history
shows "Original, as uploaded" on the first version and on no other; that version opens; Restore brings the file back byte for byte.
The file is made here with Excel's name in it: no real Excel wrote it.
Run: starbase-browser-kit run JOB testing/card690-originals-kept-input.py [firefox]"""
import io
import os
import sys
import tempfile
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CAME = "Original, as uploaded"


def excel_file(text):
    """A small workbook as Excel names itself in it, with `text` in A1."""
    main, rel = "application/vnd.openxmlformats-officedocument.spreadsheetml", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    ns = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"'
    parts = {
        "[Content_Types].xml": f'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{main}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{main}.worksheet+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>',
        "docProps/app.xml": '<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Microsoft Excel</Application></Properties>',
        "xl/workbook.xml": f'<workbook {ns} xmlns:r="{rel}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>',
        "xl/_rels/workbook.xml.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
        "xl/worksheets/sheet1.xml": f'<worksheet {ns}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{text}</t></is></c></row></sheetData></worksheet>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, words in parts.items():
            z.writestr(name, words)
    return out.getvalue()


def run(browser, base):
    wrong = []
    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        def ok(what, cond, saw=""):
            print(f"{'PASS' if cond else 'FAIL'} {what} {'' if cond else saw}", flush=True)
            if not cond:
                wrong.append(what)

        s.sign_in("ada")
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.open("drive")
        s.pg.wait_for_timeout(2000)
        api, name, first = s.ctx.request, s.unique("Sums") + ".xlsx", excel_file("from Excel")
        files = lambda: [f for f in api.get(s.base + "/api/files").json()["files"] if f["name"] == name]  # noqa: E731
        with tempfile.TemporaryDirectory() as folder:
            at = Path(folder) / name
            at.write_bytes(first)
            s.upload(str(at), target="Upload file", opener="New", expect_request="api/files")
            s.need(s.wait_for(lambda: len(files()) == 1), "the Excel file is uploaded")
        fid = files()[0]["id"]
        holds = lambda: api.get(f"{s.base}/api/files/{fid}").body()  # noqa: E731
        kept = lambda: api.get(f"{s.base}/api/files/{fid}/versions").json()  # noqa: E731
        ok("stored byte for byte, without a history", holds() == first and not kept(), kept())
        s.open("sheets", path=f"/?file={fid}&test")
        a1 = lambda: dig(s.snapshot() or {}, "cell", "input")  # noqa: E731
        s.need(s.wait_for(lambda: a1() == "from Excel", secs=60), "Sheets shows it", a1())
        for n, words in enumerate(["one", "two"], 1):
            before = holds()
            s.pg.keyboard.press("Control+Home")
            s.pg.wait_for_timeout(800)
            s.pg.keyboard.type(words, delay=60)
            s.pg.keyboard.press("Enter")
            ok(f"'{words}' in A1 is saved", s.wait_for(lambda: len(kept()) >= n and holds() != before, secs=60), kept())
        names = [v["name"] for v in kept()]
        ok("the first version has the name, and no other", names[-1:] == [CAME] and names.count(CAME) == 1, names)
        hist = lambda: s.snapshot("history") or {}  # noqa: E731
        rows = lambda: dig(hist(), "rows", default=[]) or []  # noqa: E731
        s.click_text("save-icon", settle=2)
        ok("Version history shows the name", s.wait_for(lambda: CAME in str(rows())), rows())
        s.shot(f"came-list-{browser}")
        s.click_text(f"history:row-{len(rows()) - 1}")
        ok("a click opens that version", s.wait_for(lambda: dig(hist(), "shown") is True), hist())
        s.shot(f"came-open-{browser}")
        s.click_text("history:restore", settle=3)
        ok("Restore brings the file back, byte for byte", s.wait_for(lambda: holds() == first), len(holds()))
        # Sheets loads itself again after a restore, without the test hook: opened once more with it.
        s.shot(f"came-reloaded-{browser}")
        s.open("sheets", path=f"/?file={fid}&test")
        ok("Sheets shows what came", s.wait_for(lambda: a1() == "from Excel", secs=60), a1())
        s.shot(f"came-restored-{browser}")
        names = [v["name"] for v in kept()]
        ok("and the name is still there, once", names.count(CAME) == 1, names)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
