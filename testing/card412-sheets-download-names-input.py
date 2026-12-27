#!/usr/bin/env python3
# Last updated: 2026-12-22T05:06:28Z
"""Cards 412 and 411: what is in the files Sheets' File > Download gives, and what they are called.
Real input, Chromium and Firefox. Setup (hook and routes the unit tests use): a spreadsheet renamed "Budget 2.5" with a
line break in a cell, letters outside English, a merged title over B1:D1, a hidden column C and a hidden row 4.
Then each row of File > Download is clicked for real and the saved file read back:
  names    all four are "Budget 2.5.<ending>", not "Budget 2.<ending>"
  web page opened in the browser: no hidden column or row, the title spans the two columns left, the line break is one,
           <script> is text. Control: the page saved BEFORE hiding does hold them. Once more with a chart in the sheet.
  CSV      starts with the byte-order mark, holds the hidden cells; put on the server and opened, and brought in with
           File > Import, A1 is exactly what was typed (no stray character)
  empty    an empty sheet's CSV and web page open
  opening  "Report.xlsx.xlsx" opened, typed in and saved keeps its name on the server (no rename is sent)
Then the smoke part: click, type, wheel.
Run: starbase-browser-kit run JOB testing/card412-sheets-download-names-input.py [chromium|firefox]"""
import io
import os
import sys
import tempfile
import time
import zipfile
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CELLS = {"A1": "Zoë", "B1": "Title over three", "A2": "Łódź\n東京", "B2": "shownB", "C2": "secretcolumn", "D2": "<script>window.bad=1</script>",
         "A4": "secretrow", "A5": "last", "D5": "5"}
ROWS = {"xlsx": "Microsoft Excel (.xlsx)", "pdf": "PDF document (.pdf)", "html": "Web page (.html)", "csv": "Comma-separated values (.csv)"}
CSV = ('\ufeffZoë,Title over three,,\r\n"Łódź\n東京",shownB,secretcolumn,<script>window.bad=1</script>\r\n,,,\r\n'
       "secretrow,,,\r\nlast,,,5\r\n")
# Each row of the page's table: [text as shown, columns it spans].
READ = "() => [...document.querySelectorAll('tr')].map(r => [...r.cells].map(c => [c.innerText.trim(), c.colSpan]))"


def run(browser, base):
    wrong = []

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"[{browser}] {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name} {'' if cond else detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        downloads = []

        def open_file(fid):
            """The file in a new page that downloads without a Save dialog (that dialog is card 408's test)."""
            old, s.pg = s.pg, s.ctx.new_page()
            old.close()
            s.pg.add_init_script("delete Window.prototype.showSaveFilePicker; window.showSaveFilePicker = undefined;")
            s.pg.on("download", lambda d: downloads.append(d))
            s.open("sheets", path=f"/?file={fid}&test")
            s.need(s.wait_for(lambda: s.snapshot("fileId") == fid and s.snapshot("live"), secs=60), "the file is open")

        def cell(at):
            s.hook("selection.set", range=at)
            s.wait_for(lambda: s.snapshot("active") == at, secs=5)
            return (s.snapshot("cell") or {}).get("input")

        def take(ext):
            """Clicks File > Download > the row; the file's name and bytes."""
            downloads.clear()
            s.click_text("File")
            s.click_text("Download")
            s.click_text(ROWS[ext])
            s.wait_for(lambda: downloads, secs=20)
            time.sleep(1)
            s.need(len(downloads) == 1, f"one {ext} file arrived", (len(downloads), s.snapshot("message")))
            return downloads[0].suggested_filename, Path(downloads[0].path()).read_bytes()

        def table(data):
            """The saved web page as a browser shows it."""
            pg = s.ctx.new_page()
            with tempfile.TemporaryDirectory() as d:
                f = Path(d) / "page.html"
                f.write_bytes(data)
                pg.goto(f.as_uri())
                got, bad = pg.evaluate(READ), pg.evaluate("window.bad")
            pg.close()
            ok("the web page runs nothing from a cell", bad is None, bad)
            return got

        with s.setup():
            s.sign_in("ada")
            s.open("sheets")
            for a, v in CELLS.items():
                s.hook("cell.set", cell=a, input=v)
            s.hook("home.mergeCells", range="B1:D1")
            fid = s.snapshot("fileId")
            s.need(fid and s.wait_for(lambda: s.snapshot("saveStatus") == "Saved", secs=30), "saved on the server", s.snapshot("saveStatus"))
            r = s.ctx.request.post(f"{s.base}/api/files/{fid}/rename?name={quote('Budget 2.5')}")
            s.need(r.ok, "renamed", r.status)
            named = r.json()["name"]
            s.need(named.startswith("Budget 2.5") and named.endswith(".xlsx"), "the server's name", named)
            stem = named[:-len(".xlsx")]
            open_file(fid)

        name, data = take("html")
        whole = table(data)
        flat = [c[0] for r in whole for c in r]
        ok("control: before hiding, the page holds both cells", "secretcolumn" in flat and "secretrow" in flat, whole)
        ok("control: the title spans three columns", ["Title over three", 3] in whole[0], whole[0])

        with s.setup():
            s.hook("home.hideColumns", cols="C:C")
            s.hook("home.hideRows", rows="4:4")
        want = [[["Zoë", 1], ["Title over three", 2]], [["Łódź\n東京", 1], ["shownB", 1], ["<script>window.bad=1</script>", 1]],
                [["", 1]] * 3, [["last", 1], ["", 1], ["5", 1]]]
        for ext in ROWS:
            name, data = take(ext)
            ok(f"{ext}: named after the spreadsheet", name == f"{stem}.{ext}", (name, stem))
            if ext == "html":
                got = table(data)
                ok("web page: only what is on the screen, line break and all", got == want, got)
            elif ext == "csv":
                ok("csv: byte-order mark, hidden cells kept", data.decode("utf-8") == CSV, data)
                saved_csv = data
            elif ext == "pdf":
                ok("pdf: a PDF", data.startswith(b"%PDF-") and b"%%EOF" in data[-64:], data[:20])
            else:
                z = zipfile.ZipFile(io.BytesIO(data))
                text = "".join(z.read(n).decode("utf-8") for n in z.namelist() if n.endswith(".xml"))
                xlsx_bytes = data
                ok("xlsx: opens and holds every cell", "secretcolumn" in text and "secretrow" in text and "Łódź" in text, z.namelist())
        s.shot(f"{browser}-c412-sheet")

        with s.setup():
            s.hook("insert.chart", range="D2:D5", type="column", at="F2")
        name, data = take("html")
        ok("control: this page has the chart", b"<svg" in data)
        got = table(data)
        ok("web page with a chart: the same cells", got == want, got)

        with s.setup():
            r = s.ctx.request.post(f"{s.base}/api/files?name={quote(s.unique('c412-back') + '.csv')}", data=saved_csv)
            s.need(r.ok, "the CSV is on the server", r.status)
            open_file(r.json()["id"])
        got = {a: cell(a) for a in ("A1", "A2", "C2", "A5")}
        ok("open: the CSV reads back, nothing stray in A1", got == {a: CELLS[a] for a in got}, got)

        def on_server(fid):
            """The file's name in the server's own list."""
            r = s.ctx.request.get(f"{s.base}/api/files")
            s.need(r.ok, "the server's list", r.status)
            return next((f["name"] for f in r.json()["files"] if f["id"] == fid), None)

        with s.setup():
            two = s.unique("c411-two")
            r = s.ctx.request.post(f"{s.base}/api/files?name={quote(two + '.xlsx.xlsx')}&as_is=1", data=xlsx_bytes)
            s.need(r.ok, "the file with two endings is on the server", r.status)
            two_id = r.json()["id"]
            s.need(on_server(two_id) == two + ".xlsx.xlsx", "its name has both endings", on_server(two_id))
            renames = []
            s.ctx.on("request", lambda q: renames.append(q.url) if "/rename?" in q.url else None)
            open_file(two_id)
        s.click_xy(500, 400)
        s.hook("selection.set", range="H9")
        s.pg.keyboard.type("typed", delay=40)
        s.pg.keyboard.press("Enter")
        ok("opening: the change is saved", s.wait_for(lambda: cell("H9") == "typed" and s.snapshot("saveStatus") == "Saved", secs=30), s.snapshot("saveStatus"))
        time.sleep(3)
        ok("opening: the file keeps its name", on_server(two_id) == two + ".xlsx.xlsx" and not renames, (on_server(two_id), renames))
        with s.setup():
            r = s.pg.evaluate("id => fetch(`api/files/${id}/rename?name=" + two + "-new`, {method: 'POST'}).then(r => r.ok)", two_id)
            s.need(r and s.wait_for(lambda: renames, secs=5), "control: a rename is seen", (r, renames))
            s.need(on_server(two_id) == two + "-new.xlsx", "control: the list shows a new name", on_server(two_id))

        with s.setup():
            old, s.pg = s.pg, s.ctx.new_page()
            old.close()
            s.open("sheets")
            s.need(cell("A1") in ("", None), "a new, empty spreadsheet", cell("A1"))
        s.click_text("File")
        s.click_text("Import")
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "back.csv"
            f.write_bytes(saved_csv)
            # Choosing the file is enough: the dialog has no OK button left to press.
            s.pg.locator("#rfd-input").set_input_files(str(f))
            s.wait_for(lambda: cell("A5") == "last", secs=20)
        got = {a: cell(a) for a in ("A1", "A2", "C2", "A5")}
        ok("import: the CSV reads back, nothing stray in A1", got == {a: CELLS[a] for a in got}, got)

        with s.setup():
            old, s.pg = s.pg, s.ctx.new_page()
            old.close()
            s.pg.add_init_script("delete Window.prototype.showSaveFilePicker; window.showSaveFilePicker = undefined;")
            s.pg.on("download", lambda d: downloads.append(d))
            s.open("sheets")
        name, data = take("csv")
        ok("empty sheet: the CSV is just the mark", data == b"\xef\xbb\xbf", (name, data))
        name, data = take("html")
        ok("empty sheet: the page opens with no cells", table(data) == [] and b"<table" in data, data)

        s.click_xy(500, 400)
        ok("smoke: click selects a cell", s.wait_for(lambda: s.snapshot("active") not in (None, "A1"), secs=6), s.snapshot("active"))
        s.hook("selection.set", range="A1")
        s.pg.keyboard.type("hello", delay=40)
        s.pg.keyboard.press("Enter")
        ok("smoke: typing lands in the cell", s.wait_for(lambda: cell("A1") == "hello", secs=10), cell("A1"))
        s.pg.mouse.move(500, 400)
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.shot(f"{browser}-c412-end")
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
