#!/usr/bin/env python3
"""Card 671: a PDF of Sheets brings along the fonts of the screen. File > Download > PDF with real clicks, on a new spreadsheet.
 1. The font of the cell is still on its way: the line says "Preparing the PDF...", there is no file yet; the font comes, and the
    PDF has it inside.
 2. The server can't give the font: the PDF comes all the same, and a line names the font.
 3. A letter of Czech, of Greek, an emoji and a sign: each is in the PDF's own list of letters, so it can be searched and copied.
 4. The bold of a font can't be had: it is asked for again, and the line names it.
 5. Print while a PDF waits: only the print is made, and the line says so. Its x stops one that waits.
 6. Rows of many scripts, in regular, bold and italic: all the text is found in the PDF. In Firefox its own viewer reads it as well:
    a row it can't read FAILS the script.
 7. 3,000 different Chinese letters in three styles: all are in the PDF, nothing is said to be missing.
 8. Ctrl+P: the browser's print gets a PDF with the page that is on the screen.
Pictures: the lines, the sheet and the PDFs in the browser's own viewer.
Run: starbase-browser-kit run JOB testing/card671-pdf-fonts-input.py [firefox]"""
import base64
import os
import re
import shutil
import sys
import time
import zlib
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, state  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}


def letters(pdf):
    """The letters that the PDF's ToUnicode tables name."""
    found = set()
    for raw in re.findall(rb"stream\r?\n(.*?)\r?\nendstream", pdf, re.S):
        try:
            text = zlib.decompress(raw)
        except zlib.error:
            text = raw
        if b"beginbfchar" in text or b"beginbfrange" in text:
            for code in re.findall(rb"\n<[0-9A-Fa-f]+> <([0-9A-Fa-f]+)>", text):
                found.update(bytes.fromhex(code.decode()).decode("utf-16-be", "ignore"))
    return found


ROWS = [
    ["Western", "café, Zoë, Straße, ñ, Ø"],
    ["Euro, pound", "€ 1,234.50 £ 99"],
    ["Polish", "Łukasz Wójcik, Gdańsk, ąęśćżź"],
    ["Czech", "Dvořák, Příbram, ěščřžýáíéůďťň"],
    ["Hungarian", "Győr, Erdős, tűz, őű"],
    ["Romanian", "București, Iași, ăâîșț"],
    ["Turkish", "İstanbul, Ağrı, şğı"],
    ["Baltic", "Šiauliai, Rīga, Jõgeva, ėųīļ"],
    ["Greek", "Αθήνα, Θεσσαλονίκη"],
    ["Cyrillic", "Москва, Київ, Њ"],
    ["Emoji", "ok 😀 👍 ✓"],
    ["Signs", "≤ ≥ ≠ → − ½ × “q” – — … ₂"],
    ["CJK", "東京 日本 中文"],
]
MANY = 3000


def objects(pdf):
    """Every object of a PDF of ours: its number, its dictionary, its stream unpacked."""
    out = {}
    for m in re.finditer(rb"\n(\d+) 0 obj\n(.*?)(?:stream\n(.*?)\nendstream\n?)?\nendobj", b"\n" + pdf, re.S):
        data = m[3] or b""
        out[int(m[1])] = (m[2], zlib.decompress(data) if data and b"FlateDecode" in m[2] else data)
    return out


def lines(pdf):
    """The text of each line in a PDF of ours, as a reader copies it: code by code through /ToUnicode."""
    every = objects(pdf)
    fonts = {}
    for name, number in set(re.findall(rb"/([EP]\d+) (\d+) 0 R", pdf)):
        table = every[int(re.search(rb"/ToUnicode (\d+)", every[int(number)][0])[1])][1]
        fonts[name] = {int(a, 16): bytes.fromhex(b.decode()).decode("utf-16-be") for a, b in re.findall(rb"\n<([0-9A-F]+)> <([0-9A-F]+)>(?=\n)", table) if set(a + b) != set(b"0F")}
    out = []
    for _, content in every.values():
        for piece in re.findall(rb"BT\n(.*?)ET", content, re.S):
            text = ""
            for name, strings in re.findall(rb"/([EP]\d+) [\d.]+ Tf|(\[.*?\]) TJ", piece):
                if name:
                    font, digits = fonts[name], 2 if name[:1] == b"P" else 4
                for codes in re.findall(rb"<([0-9A-F]+)>", strings):
                    text += "".join(font.get(int(codes[i : i + digits], 16), "\ufffd") for i in range(0, len(codes), digits))
            out.append(text)
    return out


def viewer(br, pdf, name):
    """The PDF in the browser's own viewer: a picture, and in Firefox the words that it reads."""
    from playwright.sync_api import sync_playwright

    with sync_playwright() as pw:
        if br == "firefox":
            prefs = {"pdfjs.disabled": False, "browser.download.open_pdf_attachments_inline": True, "pdfjs.defaultZoomValue": "page-width"}
            b = pw.firefox.launch(headless=False, firefox_user_prefs=prefs)
        else:
            b = pw.chromium.launch(headless=False, args=["--window-size=1400,1500"])
        try:
            pg = b.new_context(viewport={"width": 1300, "height": 1750}).new_page()
            try:
                pg.goto("file://" + str(Path(pdf).resolve()), wait_until="commit")
            except Exception as e:  # noqa: BLE001  the viewer takes over: the page never "arrives"
                print("viewer:", str(e)[:80], flush=True)
            time.sleep(7)
            pg.screenshot(path=f"shots/{name}-{br}.png")
            return pg.evaluate("() => document.querySelector('.textLayer').textContent") if br == "firefox" else None
        finally:
            b.close()


PRINTED = "/tmp/card671-printed.pdf"


def print_to_a_file():
    """Firefox as people have it, with its PDF viewer (Playwright switches that off, for downloads); what it prints goes to a file, without its
    print window, which no script can see."""
    from playwright.sync_api import BrowserType

    launch = BrowserType.launch
    printer = "Mozilla Save to PDF"
    prefs = {
        "pdfjs.disabled": False,
        "print.always_print_silent": True,
        "print_printer": printer,
        f"print.printer_{printer.replace(' ', '_')}.print_to_file": True,
        f"print.printer_{printer.replace(' ', '_')}.print_to_filename": PRINTED,
    }
    BrowserType.launch = lambda self, **kw: launch(self, **(kw if self.name != "firefox" else {**kw, "firefox_user_prefs": prefs}))
    return lambda: setattr(BrowserType, "launch", launch)


def screen(name):
    """The whole screen: the browser's own windows aren't in a picture of the page."""
    try:
        from PIL import ImageGrab

        ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(f"shots/{name}.png")
    except Exception as e:  # noqa: BLE001  only a picture to look at
        print(f"  no picture of the screen: {str(e)[:200]}", flush=True)


def firefox_prints():
    """8. Ctrl+P in a Firefox with its PDF viewer: it prints the page, or shows it in a tab of its own."""
    as_before = print_to_a_file()
    try:
        with Session("firefox", base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
            s.sign_in()
            s.open("sheets")
            s.hook("range.setValues", range="A1", values=[["Dvořák Αθήνα"]], parse=False)
            time.sleep(3)
            s.key("Control+p")
            out = Path(PRINTED)
            s.wait_for(lambda: len(s.ctx.pages) > 1 or out.exists(), secs=15)
            s.pg.wait_for_timeout(5000)
            screen("print-screen-firefox")
            tabs = [p for p in s.ctx.pages if p is not s.pg]
            size = out.stat().st_size if out.exists() else 0
            print(f"  firefox: {len(tabs)} new tab(s), a print file of {size} bytes", flush=True)
            s.need(tabs or size > 1000, "Firefox printed the page, or shows it in a tab of its own")
            if tabs:
                shown = tabs[0].evaluate("() => document.querySelector('.textLayer')?.textContent || ''")
                s.need("DvořákΑθήνα" in "".join(shown.split()), "the new tab shows the page, ready to print", shown)
            if size:
                shutil.copy(out, "shots/printed-firefox.pdf")
    finally:
        as_before()


def main():
    br = os.environ.get("SBK_BROWSER", "chromium")
    Path(PRINTED).unlink(missing_ok=True)
    with Session(br, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        with s.setup():
            s.sign_in()
            s.open("sheets")
            s.pg.evaluate("() => { window.showSaveFilePicker = undefined; }")
            files, late = [], []
            s.pg.on("download", lambda d: files.append(d))
            s.pg.route("**/webfonts/georgia/*.ttf", lambda r: r.continue_() if "menu" in r.request.url else late.append(r))
            s.pg.route("**/webfonts/verdana/*.ttf", lambda r: r.continue_() if "menu" in r.request.url else r.abort())
            s.hook("range.setValues", range="A1", values=[["Dvořák Αθήνα 😀 ≠"]], parse=False)
            time.sleep(2)
            s.hook("home.fontName", range="A1", name="Georgia")
            time.sleep(1)

        def pdf():
            s.click_text("File")
            s.click_text("Download")
            s.click_text("PDF (.pdf)")

        pdf()
        time.sleep(1.5)
        s.shot(f"waits-{br}")
        s.need(late and not files, "the PDF waits for the font")
        until = time.time() + 6
        while time.time() < until and not files:
            while late:
                late.pop().continue_()
            s.pg.wait_for_timeout(200)
        s.need(files, "the font came, and so did the PDF")
        made = Path(files.pop().path()).read_bytes()
        s.need(b"Gelasio" in made, "the look-alike of Georgia is inside")
        lost = set("řθή😀≠") - letters(made)
        s.need(not lost, f"every letter can be copied out of it (lost: {lost})")

        s.hook("home.fontName", range="A1", name="Verdana")
        time.sleep(2)
        pdf()
        s.need(s.wait_for(lambda: files, secs=20), "a PDF without the font that can't be had")
        time.sleep(0.5)
        s.shot(f"without-{br}")

        def bar():
            return state(s.pg).get("message_bar") or ""

        def text():
            return lines(Path(files.pop().path()).read_bytes())

        s.need("the font Verdana," in bar(), "the line names the font", bar())

        # 4. Only the bold can't be had.
        tries = []
        s.pg.route("**/webfonts/arial/bold.ttf", lambda r: (tries.append(1), r.abort()))
        s.hook("home.fontName", range="A1", name="Arial")
        s.hook("home.bold", range="A1", on=True)
        s.need(s.wait_for(lambda: tries, secs=20), "the bold was asked for")
        time.sleep(2)
        first = len(tries)
        pdf()
        s.need(s.wait_for(lambda: files, secs=9), "a PDF without the bold that can't be had, and no wait of ten seconds")
        time.sleep(0.5)
        s.shot(f"bold-{br}")
        s.need("the font Arial Bold," in bar(), "the line names the bold", bar())
        s.need(len(tries) > first, "it was asked for again")
        files.clear()

        # 5. Another one asked for while one waits, and the x.
        held = []
        s.pg.route("**/webfonts/comic-sans-ms/*.ttf", lambda r: r.continue_() if "menu" in r.request.url else held.append(r))
        s.pg.evaluate("() => { const make = URL.createObjectURL; window.__made = []; window.__saved = 0; const click = HTMLAnchorElement.prototype.click; HTMLAnchorElement.prototype.click = function () { if (this.download) window.__saved++; return click.call(this); }; URL.createObjectURL = (b) => { if (b.type === 'application/pdf') window.__made.push(b); return make.call(URL, b); }; }")
        s.hook("home.fontName", range="A1", name="Comic Sans MS")
        s.need(s.wait_for(lambda: held, secs=20), "the font is on its way")
        pdf()
        time.sleep(1)
        s.need(bar() == "Preparing the PDF…", "the PDF waits", bar())
        s.shot(f"cross-{br}")
        s.click_text("×")
        s.need(bar() == "", "its x closes the line", bar())
        while held:
            held.pop().abort()
        s.pg.wait_for_timeout(2500)
        s.need(not files and not s.pg.evaluate("window.__made.length"), "and nothing is made")
        pdf()
        s.need(s.wait_for(lambda: held, secs=5), "asked for again")
        s.key("Control+p")
        s.need(bar() == "Preparing to print… The PDF asked for just before won't be made", "the line says that the print takes its place", bar())
        s.shot(f"instead-{br}")
        until = time.time() + 6
        while time.time() < until and not s.pg.evaluate("window.__made.length"):
            while held:
                held.pop().continue_()
            s.pg.wait_for_timeout(200)
        printed = s.pg.evaluate(
            "async () => { const b = window.__made.at(-1); if (!b) return null; const a = new Uint8Array(await b.arrayBuffer()); let t = ''; for (const c of a) t += String.fromCharCode(c); return btoa(t); }"
        )
        s.need(printed and s.pg.evaluate("[window.__made.length, window.__saved].join()") == "1,0", "the print is made, the PDF isn't")
        words = lines(base64.b64decode(printed))
        s.need(words == ["Dvořák Αθήνα 😀 ≠"], "the print has the page of the screen", words)
        # The browser's print window, if there is one: away with it.
        s.pg.wait_for_timeout(4000)
        screen(f"print-window-{br}")
        s.key("Escape")
        s.pg.wait_for_timeout(1500)
        files.clear()

        # 6. Many scripts, three styles, in one PDF.
        s.hook("home.insertSheet")
        n = len(ROWS)
        s.hook("range.setValues", range="A1", values=[[kind, words, words, words] for kind, words in ROWS], parse=False)
        s.hook("home.bold", range=f"C1:C{n}", on=True)
        s.hook("home.italic", range=f"D1:D{n}", on=True)
        s.hook("home.columnWidth", cols="B:D", width=235)
        s.hook("pageLayout.pageSetup", paper="A4", fitWidth=1, fitHeight=0)
        time.sleep(3)
        s.shot(f"scripts-{br}")
        pdf()
        s.need(s.wait_for(lambda: files, secs=20), "the PDF of many scripts")
        scripts = Path(f"shots/scripts-{br}.pdf")
        scripts.write_bytes(Path(files.pop().path()).read_bytes())
        found = lines(scripts.read_bytes())
        lost = [kind for kind, words in ROWS if found.count(words) != 3]
        s.need(not lost, "every row can be read out of it, three times", lost)

        # 7. A long Chinese list, every third word bold and every third italic.
        s.hook("home.insertSheet")
        chars = [chr(0x4E00 + i) for i in range(MANY)]
        rows = [["".join(chars[i : i + 10])] * 3 for i in range(0, MANY, 10)]
        s.hook("range.setValues", range="A1", values=rows, parse=False)
        s.hook("home.bold", range=f"B1:B{len(rows)}", on=True)
        s.hook("home.italic", range=f"C1:C{len(rows)}", on=True)
        s.hook("home.columnWidth", cols="A:C", width=170)
        time.sleep(3)
        s.shot(f"chinese-{br}")
        memory = "() => performance.memory ? Math.round(performance.memory.totalJSHeapSize / 1e6) : null"
        before = s.pg.evaluate(memory)
        pdf()
        s.need(s.wait_for(lambda: files, secs=60, every=0.1), "the PDF of a long Chinese list")
        chinese = Path(f"shots/chinese-{br}.pdf")
        chinese.write_bytes(Path(files.pop().path()).read_bytes())
        print(f"  {MANY} letters in three styles: {chinese.stat().st_size} bytes, heap {before} -> {s.pg.evaluate(memory)} MB", flush=True)
        found = lines(chinese.read_bytes())
        s.need(sorted(found) == sorted(w for row in rows for w in row), "all of them are in it", len(found))
        pictures = chinese.read_bytes().count(b"/ImageMask true")
        # A few of them are in our own fonts.
        s.need(MANY - 10 <= pictures <= MANY, "each is drawn once for the three styles", pictures)
        said = state(s.pg).get("message")
        s.shot(f"chinese-after-{br}")
        s.need(not said, "nothing is said to be missing", said)

    if br == "firefox":
        firefox_prints()
    seen = viewer(br, scripts, "scripts-viewer")
    viewer(br, chinese, "chinese-viewer")
    if seen is not None:
        flat = "".join(seen.split())
        lost = [kind for kind, words in ROWS if flat.count("".join(words.split())) != 3]
        if lost:
            raise SystemExit(f"FAIL: NOT READ in Firefox's own viewer: {lost}\n{seen[:600]}")
        print("  ok: Firefox's own viewer reads every row, three times", flush=True)
    print("PASS", flush=True)


main()
