#!/usr/bin/env python3
"""Card 671: a PDF of Sheets brings along the fonts of the screen. File > Download > PDF with real clicks, on a new spreadsheet.
 1. The font of the cell is still on its way: the line says "Preparing the PDF...", there is no file yet; the font comes, and the
    PDF has it inside.
 2. The server can't give the font: the PDF comes all the same, and a line names the font.
 3. A letter of Czech, of Greek, an emoji and a sign: each is in the PDF's own list of letters, so it can be searched and copied.
Pictures: the two sentences.
Run: starbase-browser-kit run JOB testing/card671-pdf-fonts-input.py [firefox]"""
import os
import re
import sys
import time
import zlib
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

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
            for code in re.findall(rb"<[0-9A-Fa-f]+>\s*<([0-9A-Fa-f]+)>", text):
                found.update(bytes.fromhex(code.decode()).decode("utf-16-be", "ignore"))
    return found


def main():
    br = os.environ.get("SBK_BROWSER", "chromium")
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
        print("PASS", flush=True)


main()
