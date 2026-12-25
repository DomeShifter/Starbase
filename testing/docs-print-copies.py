#!/usr/bin/env python3
"""Card 540, real input: every "save a copy" button on Docs' Print page gives one download that is what its name says,
and the open file on the server stays as it was; typing goes on being saved as Word, and the document opens again.
Also: a copy that fails is said over Print, and a picture dropped on Print does nothing.
Kit form, one browser per run (SBK_BASE / SBK_BROWSER). The page is the engine's canvas and has no named targets, so
its buttons are clicked by place: the list is scrolled to its end, 48 px a row."""
import io, os, re, sys, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

SAVE_PDF = (200, 236)
FIRST = 178  # the first button, "PDF document", with the list scrolled to its end
BUTTONS = ["pdf", "docx", "xml", "wordml2003", "odt", "ott", "fodt", "rtf", "html", "md", "tex", "txt", "png"]
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="


def kind(b):
    """What a file is, from its bytes."""
    if b[:4] == b"%PDF": return "pdf" if b"%%EOF" in b[-64:] else "broken pdf"
    if b[:4] == b"\x89PNG": return "png"
    if b[:2] == b"PK":
        z = zipfile.ZipFile(io.BytesIO(b)); names = z.namelist()
        if z.testzip(): return "broken zip"
        if "word/document.xml" in names: return "docx"
        return {b"application/vnd.oasis.opendocument.text": "odt", b"application/vnd.oasis.opendocument.text-template": "ott"}.get(z.read("mimetype"), "zip")
    for sign, k in ((b"{\\rtf", "rtf"), (b"xmlPackage", "xml"), (b"word/2003/wordml", "wordml2003"), (b"opendocument", "fodt"), (b"\\documentclass", "tex"), (b"<html", "html")):
        if sign in b[:6000]: return k
    return "text" if b"keepword" in b else repr(b[:12])


def main():
    br, res = os.environ.get("SBK_BROWSER", "chromium"), {}

    def rec(k, v, d=""):
        res[k] = bool(v); print(f"  {'ok ' if v else 'BAD'} {k} {d}", flush=True)

    with Session(br, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        s.sign_in(); s.open("docs"); time.sleep(3)
        s.pg.evaluate("() => { window.showSaveFilePicker = undefined; }")
        fid = re.search(r"file=([^&]+)", s.pg.url).group(1)
        server = lambda: s.ctx.request.get(f"{s.base}/api/files/{fid}")  # noqa: E731
        text = lambda: s.snapshot("text") or ""  # noqa: E731
        page = lambda: s.snapshot("shell.filePage")  # noqa: E731
        say = lambda: str(s.snapshot("bar"))  # noqa: E731

        def saved(word):
            """The file on the server holds `word` and is a Word file."""
            def look():
                b = server().body()
                return kind(b) == "docx" and word.encode() in zipfile.ZipFile(io.BytesIO(b)).read("word/document.xml")
            return bool(s.wait_for(look, secs=20))

        def open_print():
            s.key("ctrl+p", settle=1.5); s.wait_for(lambda: page() == "print", secs=8)

        def to_list():
            s.pg.mouse.move(200, 500)
            for _ in range(14): s.pg.mouse.wheel(0, 300); time.sleep(0.12)
            time.sleep(1)

        def click(y, wait=2500):
            got = []; hear = lambda d: got.append(d)  # noqa: E731
            s.pg.on("download", hear); s.click_xy(200, y); s.pg.wait_for_timeout(wait); s.pg.remove_listener("download", hear)
            return [(d.suggested_filename, open(d.path(), "rb").read()) for d in got]

        s.hook("text.insert", text="keepword one two"); rec("the document is saved", saved("keepword"))
        name = server().headers.get("x-file-name"); stem = (name or "").rsplit(".", 1)[0]
        for i, b in enumerate(["these pages", *BUTTONS]):
            open_print()
            if i: to_list()
            if i == 1: s.shot(f"{br}-copies")
            before, t = server(), text()
            files = click(SAVE_PDF[1] if not i else FIRST + 48 * (i - 1))
            after = server()
            want = {"these pages": "pdf", "md": "text", "txt": "text"}.get(b, b)
            ends = {"these pages": "pdf", "wordml2003": "xml"}.get(b, b)
            rec(f"{b}: one download, as named", [(n.rsplit(".", 1)[-1], kind(f)) for n, f in files] == [(ends, want)], str([(n, kind(f), len(f)) for n, f in files]))
            rec(f"{b}: the open file is untouched", after.body() == before.body() and after.headers.get("etag") == before.headers.get("etag") and text() == t and page() == "print")
            for n, f in files:
                open(f"shots/{br}-{b.replace(' ', '-')}.{ends}", "wb").write(f)
            s.key("Escape", settle=1); s.click_xy(640, 500); s.key("ctrl+End", settle=0.3); s.pg.keyboard.type(f" typed{i}x"); time.sleep(0.5)
            rec(f"{b}: typing on is saved as Word under the same name", saved(f"typed{i}x") and server().headers.get("x-file-name") == name)
        print(f"  file {name!r}, copies named after {stem!r}", flush=True)

        # A copy that fails.
        open_print()
        s.pg.evaluate("() => { window.__c = URL.createObjectURL; URL.createObjectURL = () => { throw new Error('no room'); }; }")
        for b, y in (("these pages", SAVE_PDF[1]), ("odt", None)):
            if y is None: to_list(); y = FIRST + 48 * BUTTONS.index("odt")
            else: s.pg.mouse.move(200, 500); [s.pg.mouse.wheel(0, -900) for _ in range(6)]; time.sleep(1)
            n = click(y, 1500); s.shot(f"{br}-fails-{b.replace(' ', '-')}")
            rec(f"{b}: a failed copy is said", not n and re.search(r"Couldn't download \S+\." + {"these pages": "pdf"}.get(b, b) + r"\W", say()), say())
        s.pg.evaluate("() => { URL.createObjectURL = window.__c; }"); s.key("Escape", settle=1)

        # A picture dropped on Print, with text selected behind it.
        def drop():
            s.pg.evaluate("""b => { const u = Uint8Array.from(atob(b), c => c.charCodeAt(0)); const dt = new DataTransfer(); dt.items.add(new File([u], 'p.png', {type:'image/png'}));
              const c = document.querySelector('canvas'); for (const t of ['dragenter','dragover','drop']) c.dispatchEvent(new DragEvent(t, {bubbles:true, cancelable:true, dataTransfer:dt, clientX:900, clientY:300})); }""", PNG)
            time.sleep(2.5)
        s.hook("select.text", text="keepword"); before = text(); open_print(); drop()
        rec("a picture dropped on Print does nothing", text() == before and page() == "print")
        s.key("Escape", settle=1.5); rec("nor after leaving Print", text() == before and s.snapshot("selectedText") == "keepword")
        drop(); rec("control: on the page the same drop goes in", text() != before); s.key("ctrl+z", settle=1.5); time.sleep(6)

        s.pg.reload(wait_until="commit"); s.pg.wait_for_function("window.stardocs", timeout=60000); time.sleep(6)
        rec("after a reload the document opens", "keepword" in text() and "typed13x" in text(), repr(text())[:120])
    bad = [k for k, v in res.items() if not v]
    print(f"{'PASS' if not bad else 'FAIL'} [{br}] {bad}", flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
