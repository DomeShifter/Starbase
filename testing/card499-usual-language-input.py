#!/usr/bin/env python3
"""Card 499: a new document starts in the person's usual English, and a Word file from outside is kept "Original, as uploaded".
Real input, plain http, Chromium and Firefox (one per run; 4 and 5 in a fresh browser):
1 new document (the New popup's own call): inside the file en-GB and Roboto; the bar below says English (UK); smoke:
  click into the page, type "color colour", wheel-scroll; right-click "color" = marked wrong (the menu has Ignore All),
  right-click "colour" = not marked.
2 American chosen in the account: the next new document says en-US there, and "colour" is the marked one (the control
  that shows both checks can say the opposite); the first document still says en-GB.
3 a Word file with a tracked row and a tracked cell is uploaded and typed in once: Version history shows "Original, as uploaded";
  that version, downloaded, is byte for byte the upload (row mark and cell mark inside); clicking it opens it. Typed in
  again: still one "Original, as uploaded". Control: a new document typed in has an earlier version without that name.
4 an essay made in Docs and saved twice; the tutor's file over it through Drive > Version history > Upload new version;
  typed in: that file is the one named "Original, as uploaded", byte for byte, marks inside.
5 the same essay open in Docs while its file is replaced on the server's disk (a synced folder): typing makes a
  conflicted copy; typed in, the copy has no such version. The essay opened again and typed in: the second file is
  named too.
Run: starbase-browser-kit run JOB testing/card499-usual-language-input.py [firefox]"""
import io
import os
import re
import secrets
import sys
import time
import zipfile
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, context_menu, drive_search  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CAME = "Original, as uploaded"
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
MARK = 'w:author="Tutor" w:date="2026-12-01T10:00:00Z"'


def disk(base, path):
    """Where a file of this test server is on the build box, which the kit runs this on."""
    testn = int(base.rstrip("/").rsplit(":", 1)[1]) - 3100
    return Path(f"/srv/build/testdata/sstest{testn}/data") / path


def word_file(first="Essay from the tutor."):
    """A file as Word saves it, with an added row and an added cell, both tracked."""
    cell = lambda t, mark="": f"<w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/>{mark}</w:tcPr><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>"  # noqa: E731
    body = (
        f"<w:p><w:r><w:t>{first}</w:t></w:r></w:p><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid>"
        f"<w:tr>{cell('one')}{cell('two', f'<w:cellIns w:id=\"11\" {MARK}/>')}</w:tr>"
        f"<w:tr><w:trPr><w:ins w:id=\"12\" {MARK}/></w:trPr>{cell('added row')}{cell('four')}</w:tr></w:tbl><w:p/>"
    )
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    parts = {
        "[Content_Types].xml": '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}" Target="word/document.xml"/></Relationships>',
        "docProps/app.xml": '<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Microsoft Office Word</Application></Properties>',
        "word/document.xml": f"<w:document {W}><w:body>{body}</w:body></w:document>",
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for n, t in parts.items():
            z.writestr(n, t)
    return out.getvalue()


def part(b, name):
    z = zipfile.ZipFile(io.BytesIO(b))
    return z.read(name).decode() if name in z.namelist() else ""


def marks(b):
    """(tracked rows, tracked cells) in a .docx."""
    d = part(b, "word/document.xml")
    return len(re.findall(r"<w:trPr>(?:(?!</w:trPr>).)*<w:ins ", d)), d.count("<w:cellIns ")


def run(browser, base):
    """Cases 1 to 3, then 4 and 5 in a fresh browser: all in one passes the 2 GB a browser may use (Firefox)."""
    return cases(browser, base, 1) + cases(browser, base, 2)


def cases(browser, base, half):
    wrong = []
    tag = f"[{browser}]"

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"{tag} {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"{tag} {name} {'' if cond else detail}", flush=True)
        return cond

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        api = s.ctx.request

        def usual(lang):
            # The scheme too: this browser is light, and Drive would first ask which of the two to keep.
            r = api.post(s.base + "/api/me/settings", data={"changes": {"spell": {"v": {"on": True, "lang": lang, "grammar": True}}, "scheme": {"v": "light"}}})
            s.need(r.status == 200, f"{lang} is saved to the account", r.text()[:200])

        def bytes_of(fid):
            r = api.get(f"{s.base}/api/files/{fid}")
            if r.status != 200:
                raise RuntimeError(f"file {fid}: {r.status}")
            return r.body()

        def versions(fid):
            r = api.get(f"{s.base}/api/files/{fid}/history")
            if r.status != 200:
                raise RuntimeError(f"history {fid}: {r.status}")
            return r.json()["versions"]

        def new_doc():
            r = api.post(f"{s.base}/api/new?kind=doc&name={quote(s.unique('c499 new'))}&folder=&token={secrets.token_hex(12)}")
            s.need(r.status == 201, "a new document is made", r.text()[:200])
            return r.json()["id"]

        def show(fid):
            s.open("docs", path=f"/docs/?file={fid}&test")
            s.need(s.wait_for(lambda: s.snapshot("shell.page") == "live", secs=60), "the document is open", s.snapshot("shell.page"))
            s.need(s.wait_for(lambda: s.snapshot("spell.dictionary") == "ready", secs=60), "the dictionaries are in", s.snapshot("spell"))

        text = lambda: s.snapshot("text") or ""  # noqa: E731
        saved = lambda n, fid: s.wait_for(lambda: len(versions(fid)) >= n, secs=60)  # noqa: E731

        def type_word(word):
            """Types `word` and gives the middle of it on the screen."""
            s.pg.keyboard.type(word, delay=60)
            s.need(s.wait_for(lambda: text().rstrip().endswith(word), secs=15), f"{word} is typed", text()[-60:])
            time.sleep(1.5)
            c = s.snapshot("caret") or {}
            return c["x"] - 16, c["y"] + (c.get("h") or 16) / 2

        def marked(xy, tries=4):
            """Whether the word there is marked: its menu offers to ignore it."""
            for _ in range(tries):
                s.right_click_xy(*xy)
                if s.wait_for(lambda: "context: Ignore All" in (s.snapshot("targets") or {}), secs=3):
                    s.key("Escape")
                    return True
                s.key("Escape")
                time.sleep(1.5)
            return False

        def both_words(lang, name):
            s.click_xy(640, 420)
            a = type_word("color")
            s.pg.keyboard.type(" ", delay=60)
            b = type_word("colour")
            s.pg.keyboard.press("Enter")  # the word at the caret is never marked
            time.sleep(2)
            got = (marked(a), marked(b))
            s.shot(f"{browser}-c499-{lang}")
            ok(f"{name}: (color, colour) marked wrong", got == ((True, False) if lang == "en-GB" else (False, True)), got)

        def new_document(lang, bar, name):
            fid = new_doc()
            styles = part(bytes_of(fid), "word/styles.xml")
            found = re.search(r'<w:lang w:val="([^"]+)"', styles)
            ok(f"{name}: the file says {lang}", bool(found) and found[1] == lang, found and found[1])
            ok(f"{name}: the file says Roboto", 'w:ascii="Roboto"' in styles, styles[:80])
            show(fid)
            ok(f"{name}: the bar below says {bar}", s.wait_for(lambda: s.snapshot("shell.detailsBar.language") == lang, secs=10), s.snapshot("shell.detailsBar"))
            both_words(lang, name)
            return fid

        with s.setup():
            s.sign_in("ada")
            usual("en-GB")
            # There from the start: one added just before the click can be too late, and the browser's own dialog opens.
            s.pg.on("filechooser", lambda _: None)
        if half == 1:
            first = new_document("en-GB", "English (UK)", "British")

            # Smoke: the wheel moves the page (the click and the typing are asserted above).
            y = lambda: ((s.snapshot("shell.pageRects") or [[0, 0]])[0])[1]  # noqa: E731
            y0 = y()
            s.pg.mouse.move(640, 450)
            s.pg.mouse.wheel(0, 500)
            ok("smoke: the wheel scrolls the page", s.wait_for(lambda: y() < y0 - 50, secs=8), (y0, y()))

            ok("control: a new document typed in keeps an earlier version", saved(1, first), versions(first))
            ok("control: without the name", CAME not in [v["name"] for v in versions(first)], versions(first))

            usual("en-US")
            try:
                ok("American: another document", new_document("en-US", "English (US)", "American") != first, first)
                show(first)
                ok("the first document is still British", s.wait_for(lambda: s.snapshot("shell.detailsBar.language") == "en-GB", secs=10), s.snapshot("shell.detailsBar"))
            finally:
                usual("en-GB")

            # A Word file from outside.
            came = word_file()
            with s.setup():
                s.need(marks(came) == (1, 1), "the seed has a tracked row and a tracked cell", marks(came))
                r = api.post(f"{s.base}/api/files?name={quote(s.unique('c499 essay'))}.docx&as_is=1", data=came)
                s.need(r.status == 201, "the Word file is uploaded", r.text()[:200])
                fid = r.json()["id"]
                show(fid)
                s.need(s.wait_for(lambda: "Essay from the tutor" in text(), secs=30), "its text shows", text()[:80])
            s.click_xy(640, 420)
            s.key("ctrl+End")
            s.pg.keyboard.type("typed once", delay=50)
            ok("the first save keeps a version", saved(1, fid), versions(fid))
            time.sleep(3)
            names = [v["name"] for v in versions(fid)]
            ok("the oldest version is named", bool(names) and names[-1] == CAME and names.count(CAME) == 1, names)
            print(f"FACT {tag} marks (rows, cells) in the file after Docs saved it:", marks(bytes_of(fid)), flush=True)
            if names:
                kept = api.get(f"{s.base}/api/files/{fid}/versions/{versions(fid)[-1]['v']}").body()
                ok("it is the uploaded file, byte for byte", kept == came, (len(kept), len(came)))
                ok("the row mark and the cell mark are in it", marks(kept) == (1, 1), marks(kept))
            rows = lambda: s.snapshot("shell.versions.rows") or []  # noqa: E731
            s.click_xy(*s._locate("save-icon"), settle=3)
            ok("Version history shows the name", s.wait_for(lambda: CAME in str(rows()), secs=20), rows())
            s.shot(f"{browser}-c499-history")
            last = len(rows()) - 1
            s.click_text(f"history:row-{last}")
            ok("a click opens that version", s.wait_for(lambda: s.snapshot("shell.versions.selected") not in (None, "current") and "Essay from the tutor" in text() and "typed once" not in text(), secs=20), (s.snapshot("shell.versions.selected"), text()[:80]))
            s.shot(f"{browser}-c499-as-it-came")
            show(fid)
            before = len(versions(fid))
            s.click_xy(640, 420)
            s.key("ctrl+End")
            s.pg.keyboard.type(" and again", delay=50)
            ok("a later save keeps a version too", saved(before + 1, fid), versions(fid))
            names = [v["name"] for v in versions(fid)]
            ok("still one of that name", names.count(CAME) == 1 and names[-1] == CAME, names)

        if half == 2:
            # The tutor's file over an essay that has a history: Drive's "Upload new version".
            def add(words):
                """Types at the end of the open document."""
                s.click_xy(640, 420)
                s.key("ctrl+End")
                s.pg.keyboard.type(words, delay=50)

            def came_of(fid):
                """What the versions named "Original, as uploaded" hold, oldest first."""
                return [api.get(f"{s.base}/api/files/{fid}/versions/{v['v']}").body() for v in reversed(versions(fid)) if v["name"] == CAME]

            essay = new_doc()
            row = lambda fid: next(f for f in api.get(s.base + "/api/files").json()["files"] if f["id"] == fid)  # noqa: E731
            name, folder = row(essay)["name"], row(essay)["folder"]
            show(essay)
            for i, words in enumerate(["My own essay.", " More of it."]):
                add(words)
                s.need(saved(i + 1, essay), f"save {i + 1} of the essay", versions(essay))
                time.sleep(3)
            ok("essay: no such version yet", came_of(essay) == [], versions(essay))
            first_file, second_file = word_file("First file of the tutor."), word_file("Second file of the tutor.")
            picked = Path(f"/tmp/c499-{browser}-{secrets.token_hex(4)}.docx")
            picked.write_bytes(first_file)
            s.open("drive")
            time.sleep(2)
            drive_search(s, name[:-5])
            context_menu(s.pg, name, "Version history")
            s.need(s.wait_for(lambda: "history:upload" in (s.snapshot("targets") or {}), secs=20), "Version history is open in Drive", s.snapshot("targets"))
            s.upload(str(picked), target="history:upload", expect_request=f"api/files/{essay}")
            picked.unlink()
            ok("upload new version: the essay is the tutor's file now", s.wait_for(lambda: bytes_of(essay) == first_file, secs=20), len(bytes_of(essay)))
            ok("upload new version: still no such version", came_of(essay) == [], versions(essay))
            n = len(versions(essay))
            show(essay)
            s.need(s.wait_for(lambda: "First file" in text(), secs=30), "the tutor's file shows", text()[:80])
            add("My answer.")
            ok("upload new version: Docs saves over it", saved(n + 1, essay), versions(essay))
            got = came_of(essay)
            ok("upload new version: the tutor's file is kept as it came, byte for byte", got == [first_file], [len(g) for g in got])
            ok("upload new version: its row mark and cell mark are in it", bool(got) and marks(got[0]) == (1, 1), got and marks(got[0]))
            s.shot(f"{browser}-c499-tutor")

            # The same file replaced on the disk while it is open here.
            time.sleep(3)
            at = disk(s.base, f"{folder}/{name}")
            s.need(at.is_file(), "the essay is on this box's disk", at)
            at.write_bytes(second_file)
            s.pg.keyboard.type(" And another thing.", delay=50)
            copies = lambda: [f for f in api.get(s.base + "/api/files").json()["files"] if name[:-5] in f["name"] and "conflicted copy" in f["name"]]  # noqa: E731
            ok("replaced while open: a conflicted copy is made", s.wait_for(lambda: len(copies()) == 1, secs=60), copies())
            ok("replaced while open: the essay is still the tutor's second file", bytes_of(essay) == second_file, len(bytes_of(essay)))
            if copies():
                copy = copies()[0]["id"]
                show(copy)
                add("In the copy.")
                ok("conflicted copy: a save keeps a version", saved(1, copy), versions(copy))
                ok("conflicted copy: no such version", came_of(copy) == [], versions(copy))
            n = len(versions(essay))
            show(essay)
            s.need(s.wait_for(lambda: "Second file" in text(), secs=30), "the second file shows", text()[:80])
            add("My answer to that.")
            ok("replaced while open: Docs saves over it", saved(n + 1, essay), versions(essay))
            ok("replaced while open: both files are kept as they came", came_of(essay) == [first_file, second_file], [v["name"] for v in versions(essay)])
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
