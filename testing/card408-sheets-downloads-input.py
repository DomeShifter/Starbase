#!/usr/bin/env python3
# Last updated: 2026-12-22T00:55:08Z
"""Card 408: each row of Sheets' File > Download gives its file at the FIRST click on a freshly opened page.
Real input, Chromium and Firefox. Setup (hook, the commands the unit tests run): a new spreadsheet with two sheets, the
first one open: a comma, quotes, a line break, letters outside English, a formula, a number and a percent format.
For each row (Excel, PDF, Web page, CSV) the file is opened again in a fresh page, then File > Download > row is clicked:
  plain   the page has no save picker (Firefox, or any browser on plain http): the browser downloads the file.
  dialog  Chromium only, on https or localhost: the page asks Chromium for its own Save dialog, a real window. The first
          "download" waits there for an answer, so a script that only waits for a download event sees nothing (that was
          card 408's "the first Excel download never arrives"). Return is pressed in the dialog; the file is read from disk.
Then CSV once more through Search the menus (Alt+/). Each file is read back: name, content, and only the open sheet (Excel:
both sheets). At the end a fresh page still shows the same cells; the smoke part (click, type, wheel) is the control that
the same read does see a change.
Run: starbase-browser-kit run JOB testing/card408-sheets-downloads-input.py [chromium|firefox]"""
import io
import os
import subprocess
import sys
import time
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CELLS = {"A1": "Name", "B1": "Price", "A2": "Smith, Ann", "B2": "1234.5", "A3": 'the "big" one', "B3": "=B2*2",
         "A4": "two\nlines", "A5": "Zoë 東京 Łódź", "B5": "0.25"}
CSV = ('\ufeffName,Price\r\n"Smith, Ann","1,234.50"\r\n"the ""big"" one","2,469.00"\r\n"two\nlines",\r\nZoë 東京 Łódź,25%\r\n')
ROWS = {"xlsx": "Microsoft Excel (.xlsx)", "pdf": "PDF document (.pdf)", "html": "Web page (.html)", "csv": "Comma-separated values (.csv)"}


def windows():
    """Visible X windows big enough to be a dialog: {id: name}."""
    ids = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", ".*"], capture_output=True, text=True).stdout.split()
    out = {}
    for w in ids:
        geo = subprocess.run(["xdotool", "getwindowgeometry", "--shell", w], capture_output=True, text=True).stdout
        size = dict(x.split("=") for x in geo.split() if "=" in x)
        if int(size.get("WIDTH", 0)) > 200:
            out[w] = subprocess.run(["xdotool", "getwindowname", w], capture_output=True, text=True).stdout.strip()
    return out


def content(ext, data):
    """What is wrong with the file, or '' when it is right."""
    if ext == "csv":
        return "" if data.decode("utf-8") == CSV else f"csv is {data!r}"
    if ext == "html":
        text = data.decode("utf-8")
        gone = [w for w in ("<table", "Smith, Ann", "1,234.50", "2,469.00", "Zoë 東京 Łódź", "25%") if w not in text]
        return f"page misses {gone}" if gone else ("page holds the other sheet" if "othersheet" in text else "")
    if ext == "pdf":
        return "" if data.startswith(b"%PDF-") and b"%%EOF" in data[-64:] and len(data) > 500 else f"not a PDF: {data[:20]!r}, {len(data)} bytes"
    z = zipfile.ZipFile(io.BytesIO(data))
    text = "".join(z.read(n).decode("utf-8") for n in z.namelist() if n.endswith(".xml"))
    sheets = [n for n in z.namelist() if n.startswith("xl/worksheets/sheet")]
    gone = [w for w in ("Smith, Ann", "Zoë 東京 Łódź", "othersheet") if w not in text]
    return f"workbook misses {gone}" if gone else ("" if len(sheets) == 2 else f"sheets {sheets}")


def run(browser, base):
    wrong = []
    started = time.time()

    def saved(ext):
        """Files the Save dialog wrote in this run (it starts in the home folder)."""
        return [f for f in Path.home().glob(f"ui-sheets-*.{ext}") if f.stat().st_mtime >= started]

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"[{browser}] {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name} {'' if cond else detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        def read():
            got = {}
            for a in CELLS:
                s.hook("selection.set", range=a)
                s.wait_for(lambda: s.snapshot("active") == a, secs=5)
                got[a] = (s.snapshot("cell") or {}).get("input")
            return got

        with s.setup():
            s.sign_in("ada")
            s.open("sheets")
            for a, v in CELLS.items():
                s.hook("cell.set", cell=a, input=v)
            s.hook("home.numberFormat", range="B2:B3", code="#,##0.00")
            s.hook("home.numberFormat", range="B5", code="0%")
            s.hook("home.insertSheet")
            s.hook("cell.set", cell="A1", input="othersheet")
            s.hook("sheet.activate", sheet=0)
            fid = s.snapshot("fileId")
            s.need(fid and s.wait_for(lambda: s.snapshot("saveStatus") == "Saved", secs=30), "saved on the server", s.snapshot("saveStatus"))
            before = read()
            s.need(before == CELLS, "the cells are as typed", before)

        downloads = []

        def fresh(picker):
            """The file in a new page: nothing has been downloaded or clicked in it yet."""
            old, s.pg = s.pg, s.ctx.new_page()
            old.close()
            if not picker:
                s.pg.add_init_script("delete Window.prototype.showSaveFilePicker; window.showSaveFilePicker = undefined;")
            s.pg.on("download", lambda d: downloads.append(d))
            downloads.clear()
            s.open("sheets", path=f"/?file={fid}&test")
            s.need(s.wait_for(lambda: s.snapshot("fileId") == fid and s.snapshot("live"), secs=60), "the file is open")
            s.hook("sheet.activate", sheet=0)
            has = s.pg.evaluate("typeof window.showSaveFilePicker === 'function'")
            s.need(has == picker, f"save picker present is {picker}", has)

        def take(mode, had, ext, how):
            """The file the click gave: read back and checked."""
            if mode == "dialog":
                s.wait_for(lambda: set(windows()) - set(had), secs=15)
                new = {w: n for w, n in windows().items() if w not in had}
                ok(f"{how}: Chromium's Save dialog opens", len(new) == 1, windows())
                if len(new) != 1:
                    return
                time.sleep(1)
                subprocess.run(["xdotool", "windowfocus", "--sync", next(iter(new))], timeout=10)
                subprocess.run(["xdotool", "key", "Return"])
                s.wait_for(lambda: saved(ext), secs=15)
                time.sleep(1)
                files = saved(ext)
                ok(f"{how}: one file saved", len(files) == 1, files)
                data = files[0].read_bytes() if files else b""
                for f in files:
                    f.unlink()
            else:
                s.wait_for(lambda: downloads, secs=15)
                time.sleep(1)
                ok(f"{how}: one download, named .{ext}", len(downloads) == 1 and downloads[0].suggested_filename.endswith("." + ext),
                   ([d.suggested_filename for d in downloads], s.snapshot("message")))
                data = Path(downloads[0].path()).read_bytes() if downloads else b""
            if data:
                bad = content(ext, data)
                ok(f"{how}: right content ({len(data)} bytes)", not bad, bad)
            else:
                ok(f"{how}: the file has content", False, "empty")

        for mode in ("plain", "dialog") if browser == "chromium" else ("plain",):
            for ext, row in ROWS.items():
                with s.setup():
                    fresh(mode == "dialog")
                    had = windows()
                s.click_text("File")
                s.click_text("Download")
                if ext == "csv":
                    s.shot(f"{browser}-c408-{mode}-menu")
                s.click_text(row)
                take(mode, had, ext, f"{mode}, first click, {row}")

        with s.setup():
            fresh(False)
        s.key("alt+slash")
        s.pg.keyboard.type("comma-separated", delay=40)
        time.sleep(1)
        s.key("Return")
        take("plain", {}, "csv", "Search the menus")

        with s.setup():
            fresh(False)
        after = read()
        ok("the spreadsheet is unchanged", after == before, after)
        s.click_xy(500, 400)
        ok("smoke: click selects a cell", s.wait_for(lambda: s.snapshot("active") != "B5", secs=6), s.snapshot("active"))
        s.hook("selection.set", range="A1")
        s.pg.keyboard.type("hello", delay=40)
        s.pg.keyboard.press("Enter")
        ok("control: the same read sees a typed change", s.wait_for(lambda: read()["A1"] == "hello", secs=10), read())
        s.pg.mouse.move(500, 400)
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.shot(f"{browser}-c408-end")
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
