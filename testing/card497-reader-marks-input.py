#!/usr/bin/env python3
"""Card 497 real input: who may only read a document sees its open suggestions as marks and can settle none.
ada owns a file with one added and one struck word, both suggested; bob may only read it.
reader  bob opens it: Viewing, marks on, no Accept or Reject in the Comments panel, and typed letters change nothing.
history bob opens the version history and closes it again: the marks are still there.
role    bob may edit at first and has the page open; ada makes him a reader. Marks all the time, then Viewing with marks.
viewer, commenter   bob may only read, or only comment: he can't settle a suggestion by the menu, the right-click menu, the
        keys or the Comments panel; his copy, PDF and print have the text from before the suggestions. ada can, as a control.
link    somebody without an account opens a public link, once with Download allowed and once View only: marks, and no click or key
        settles one. With Download the copy and the print are from before the suggestions; with View only nothing is copied.
own     ada picks Viewing in the mode box: the text with the suggestions accepted. Editing again: the marks are back.
SBK_BASE / SBK_BROWSER come from the browser kit; arguments name the parts.
"""
import base64, io, json, os, re, secrets, subprocess, sys, time, zipfile, zlib

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from PIL import Image  # noqa: E402
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
BY = 'w:author="Cleo" w:date="2026-03-01T10:00:00Z"'
BODY = ('<w:p><w:r><w:t xml:space="preserve">Water the </w:t></w:r>'
        f'<w:del w:id="1" {BY}><w:r><w:delText>ferns</w:delText></w:r></w:del>'
        f'<w:ins w:id="2" {BY}><w:r><w:t>mosses</w:t></w:r></w:ins>'
        '<w:r><w:t xml:space="preserve"> on Monday</w:t></w:r></w:p>')
BEFORE, ACCEPTED = ([f'<w:p><w:r><w:t>Water the {plant} on Monday</w:t></w:r></w:p>'] for plant in ("ferns", "mosses"))
ONLY_SUGGESTED = "Nothing was copied: these words are only a suggestion so far."
PRINT = (200, 150)  # Docs' Print page is the engine's canvas and has no named targets
COLUMN_X = (1246, 98)  # closes the Comments column of the public page, which has no named targets
# Every PDF the page makes, whether it is saved or printed.
PDFS = """(() => { window.showSaveFilePicker = undefined; window.__pdfs = [];
  const make = URL.createObjectURL.bind(URL);
  URL.createObjectURL = b => { if (b && b.size) b.arrayBuffer().then(a => { const u = new Uint8Array(a);
    if (u[0] == 37 && u[1] == 80 && u[2] == 68) { let s = ''; for (let i = 0; i < u.length; i += 8192) s += String.fromCharCode(...u.subarray(i, i + 8192)); window.__pdfs.push(btoa(s)); } });
    return make(b); }; })()"""


def docx(body=BODY):
    head, pk = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>', "http://schemas.openxmlformats.org/package/2006"
    main = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    parts = {
        "[Content_Types].xml": f'{head}<Types xmlns="{pk}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                               f'<Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{main}"/></Types>',
        "_rels/.rels": f'{head}<Relationships xmlns="{pk}/relationships"><Relationship Id="rId1" Type="{rel}" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'{head}<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, xml in parts.items():
            z.writestr(name, xml)
    return out.getvalue()


class Doc:
    def __init__(self, s, name, role, body=BODY):
        self.s = s
        s.sign_in("ada")
        r = s.ctx.request.post(f"{s.base}/api/files?folder=ada&name={name}-{secrets.token_hex(3)}.docx&as_is=1", data=docx(body))
        assert r.status < 300, f"upload {r.status} {r.text()[:120]}"
        self.id = r.json()["id"]
        self.share(role)

    def share(self, role):
        r = self.s.ctx.request.post(f"{self.s.base}/api/files/{self.id}/sharing", headers={"content-type": "application/json"}, data=json.dumps({"people": {"bob": role}}))
        assert r.status < 400, f"sharing {r.status} {r.text()[:120]}"

    def link(self, no_download):
        r = self.s.ctx.request.post(f"{self.s.base}/api/files/{self.id}/sharing", headers={"content-type": "application/json"}, data=json.dumps({"public": {"on": True, "no_download": no_download}}))
        token = ((r.json() or {}).get("public") or {}).get("token")
        assert r.status < 400 and token, f"public link {r.status}"
        return f"{self.s.base}/api/public/{token}"

    def open(self, who):
        self.s.sign_in(who)
        self.s.open("docs", path=f"/docs/?file={self.id}&test")
        assert self.s.wait_for(lambda: self.s.snapshot("shell.pageRects") and self.s.snapshot("shell.mode"), secs=60), "not opened"
        time.sleep(2)

    def marks(self):
        v = self.s.hook("view.state") or {}
        return self.s.snapshot("shell.mode"), v.get("showMarkup")

    def file(self):
        r = self.s.ctx.request.get(f"{self.s.base}/api/files/{self.id}")
        assert r.status == 200, f"download {r.status}"
        return r.body()


def reader(s, shot):
    d = Doc(s, "c497-reader", "view")
    was = d.file()
    d.open("bob")
    res = {"Viewing, with marks": bool(s.wait_for(lambda: d.marks() == ("viewing", True), secs=10))}
    shot("reader")
    s.hook("view.commentsPane", value=True)
    time.sleep(1)
    shot("reader-panel")
    rows = s.snapshot("suggestionRows") or []
    res["listed, with nothing to accept or reject"] = len(rows) == 1 and rows[0]["buttons"] is False and not s.snapshot("settleAll")
    s.hook("select.text", text="Monday")
    time.sleep(0.5)
    c = s.snapshot("caret")
    if c:
        s.click_xy(c["x"] - 4, c["y"] + c["h"] / 2)
    subprocess.run(["xdotool", "type", "--delay", "60", "xyz"], check=True)
    time.sleep(3)
    res["typing changes nothing"] = d.file() == was
    return res


def history(s, shot):
    d = Doc(s, "c497-history", "view")
    d.open("bob")
    assert s.wait_for(lambda: d.marks() == ("viewing", True), secs=10), f"marks {d.marks()}"
    s.click_text("menu:File")
    s.click_text("Version history")
    time.sleep(3)
    shot("history")
    s.key("Escape", settle=2.0)
    return {"the marks are still there": bool(s.wait_for(lambda: d.marks() == ("viewing", True), secs=10))}


def role(s, shot):
    d = Doc(s, "c497-role", "edit")
    d.open("bob")
    res = {"an editor sees the marks": d.marks() == ("editing", True)}
    owner = s.pw.request.new_context()
    for path, body in (("/api/login", {"username": "ada", "password": "adapassword"}), (f"/api/files/{d.id}/sharing", {"people": {"bob": "view"}})):
        r = owner.post(s.base + path, headers={"content-type": "application/json"}, data=json.dumps(body))
        assert r.status < 400, f"{path} {r.status}"
    seen = []
    res["a reader now"] = bool(s.wait_for(lambda: seen.append(d.marks()) or seen[-1][0] == "viewing", secs=40))
    time.sleep(1)
    seen.append(d.marks())
    shot("role")
    res["marks all the time"] = all(m for _, m in seen)
    return res


def clipboard(kind="UTF8_STRING"):
    r = subprocess.run(["xclip", "-selection", "clipboard", "-o", "-t", kind], capture_output=True, timeout=10)
    return r.stdout.decode("utf-8", "replace")


def drawn(pdf):
    """What is drawn in a PDF: its packed parts, without the one about the file (name, time)."""
    assert pdf.startswith(b"%PDF"), "no PDF"
    out, at = [], 0
    while (m := re.compile(rb"stream\r?\n").search(pdf, at)):
        end = pdf.index(b"endstream", m.end())
        if b"FlateDecode" in pdf[pdf.rindex(b" obj", 0, m.start()):m.start()]:
            part = zlib.decompressobj().decompress(pdf[m.end():end])
            if b"xmpmeta" not in part:
                out.append(part)
        at = end + 9
    assert out, "nothing was unpacked"
    return sorted(out)


def paper(s, how):
    n = s.pg.evaluate("window.__pdfs.length")
    if how == "print":
        s.key("ctrl+p", settle=1.5)
        assert s.wait_for(lambda: s.snapshot("shell.filePage") == "print", secs=10), "Print isn't open"
        s.click_xy(*PRINT, name="Print")
    else:
        for row in ("menu:File", "Download", "PDF document (.pdf)"):
            s.click_text(row)
    assert s.wait_for(lambda: s.pg.evaluate("window.__pdfs.length") > n, secs=40), f"no PDF by {how}"
    return drawn(base64.b64decode(s.pg.evaluate("window.__pdfs[window.__pdfs.length - 1]")))


def focus_word(s, word):
    """The word selected, and where it is on the screen."""
    s.hook("select.text", text=word)
    time.sleep(0.6)
    c = s.snapshot("caret")
    assert c, f"no caret after selecting {word}"
    return c["x"] - 8, c["y"] + c["h"] / 2


def labels(s):
    snap = s.snapshot()
    return [*(snap.get("targets") or {}), *(snap.get("label_clashes") or {})]


def accept_by_menu(s, word):
    focus_word(s, word)
    for row in ("menu:Tools", "Review suggested edits", "Accept suggestion"):
        s.click_text(row)
    time.sleep(1)


def person(s, shot, role, mode):
    plain = {name: Doc(s, f"c497-{name}", "view", body[0]) for name, body in (("before", BEFORE), ("accepted", ACCEPTED))}
    d = Doc(s, f"c497-{role}", role)
    was = d.file()
    s.ctx.add_init_script(PDFS)
    d.open("bob")
    res = {"marks": bool(s.wait_for(lambda: d.marks() == (mode, True), secs=10))}
    shot(role)
    text = s.snapshot("text")

    accept_by_menu(s, "mosses")
    shot(f"{role}-menu")
    for _ in range(3):
        s.key("Escape")
    x, y = focus_word(s, "mosses")
    have = []
    for _ in range(2):  # Firefox sometimes drops the first right-click after a key
        s.right_click_xy(x, y)
        time.sleep(1)
        have = [n for n in labels(s) if n.startswith("context:")]
        if have:
            break
    shot(f"{role}-right-click")
    print(f"  {role} right-click: {have}", flush=True)
    res["right-click: nothing to settle"] = "context: Copy" in have and not [n for n in have if re.search("accept|reject|refuse", n, re.I)]
    s.key("Escape")
    for k in ("Delete", "BackSpace", "ctrl+x", "ctrl+z", "Return"):
        focus_word(s, "mosses")
        s.key(k, settle=0.4)
    s.hook("view.commentsPane", value=True)
    time.sleep(1)
    rows = s.snapshot("suggestionRows") or []
    res["the panel lists it without buttons"] = len(rows) == 1 and rows[0]["buttons"] is False and not s.snapshot("settleAll")
    s.hook("view.commentsPane", value=False)
    time.sleep(3)
    res["nothing was settled"] = (s.snapshot("text"), d.file()) == (text, was)

    x, y = focus_word(s, "Monday")
    s.click_xy(x, y)
    s.key("ctrl+a")
    s.key("ctrl+c", settle=1.5)
    words, page = clipboard().strip(), clipboard("text/html")
    print(f"  {role} copied {words!r}", flush=True)
    res["a copy is from before the suggestions"] = words == "Water the ferns on Monday" and "mosses" not in page
    focus_word(s, "mosses")
    s.key("ctrl+c", settle=1.0)
    bar = (s.snapshot("bar") or {}).get("text") or ""
    shot(f"{role}-copy")
    res["a copy of only suggested words says so"] = bar == ONLY_SUGGESTED and clipboard().strip() == words

    papers = {how: paper(s, how) for how in ("download", "print")}
    made = {}
    for name, other in plain.items():
        other.open("bob")
        made[name] = paper(s, "download")
    assert made["before"] != made["accepted"], "the two papers can't be told apart"
    res["PDF and print are from before the suggestions"] = all(p == made["before"] for p in papers.values())

    d.open("ada")
    accept_by_menu(s, "mosses")
    res["control: the owner settles it by the same menu"] = bool(s.wait_for(lambda: b"w:ins " not in zipfile.ZipFile(io.BytesIO(d.file())).read("word/document.xml"), secs=25))
    return res


def viewer(s, shot):
    return person(s, shot, "view", "viewing")


def commenter(s, shot):
    return person(s, shot, "comment", "commenting")


def picture(s, left, top, right, bottom):
    """A part of the page as it is drawn, in shares of its width and height."""
    im = Image.open(io.BytesIO(s.pg.screenshot())).convert("RGB")
    w, h = im.size
    return im.crop((int(w * left), int(h * top), int(w * right), int(h * bottom)))


def coloured(s):
    """Where the sheet is in colour: the marks of suggestions, as the page itself is black on white."""
    part = picture(s, 0.15, 0.15, 0.65, 0.6)
    w, _ = part.size
    x, y = (int(s.pg.evaluate(f"inner{side}") * 0.15) for side in ("Width", "Height"))
    return sorted((x + i % w, y + i // w) for i, p in enumerate(zip(*[iter(part.tobytes())] * 3)) if max(p) - min(p) > 60)


def link(s, shot):
    """The public page has no test hook: real mouse and keys, the clipboard and the picture."""
    made = {name: Doc(s, f"c497-link-{name}", "view", body[0]) for name, body in (("before", BEFORE), ("accepted", ACCEPTED))}
    docs = {"download": Doc(s, "c497-link", "view"), "view only": Doc(s, "c497-link-only", "view")}
    was = {k: d.file() for k, d in docs.items()}
    links = {k: d.link(k == "view only") for k, d in docs.items()}
    plain = {name: d.link(False) for name, d in made.items()}
    s.ctx.clear_cookies()

    def visit(url, name):
        s.pg.goto(url, wait_until="commit")
        time.sleep(20)  # the app starts, reads the file and draws
        shot(f"link-{name}")

    def printed(name):
        """The paper as the Print page shows it: a public page has no way to save a PDF from there."""
        s.key("ctrl+p", settle=4.0)
        shot(f"link-{name}-print")
        return picture(s, 0.5, 0.25, 0.83, 0.93).tobytes()

    res, papers = {}, {}
    for name, url in plain.items():
        visit(url, name)
        if name == "before":
            bare = len(coloured(s))
        papers[name] = printed(name)
    assert papers["before"] != papers["accepted"], "the two papers can't be told apart"
    for name, url in links.items():
        visit(url, name.replace(" ", "-"))
        where = coloured(s)
        marks, word = len(where), where[len(where) * 9 // 10] if where else (445, 188)  # in the added word, which is the last
        print(f"  link, {name}: coloured {marks}, the word at {word}, without suggestions {bare}", flush=True)
        res[f"{name}: marks"] = marks > bare + 40
        s.click_xy(*word)
        s.right_click_xy(*word)
        time.sleep(1)
        shot(f"link-{name.replace(' ', '-')}-right-click")
        s.key("Escape")
        for k in ("ctrl+a", "Delete", "ctrl+x", "ctrl+z", "Return"):
            s.key(k, settle=0.4)
        s.click_xy(*word)  # a selection has a colour of its own
        res[f"{name}: the marks are still there"] = len(coloured(s)) > bare + 40
        subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"untouched", check=True, timeout=10, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        s.click_xy(*word)
        s.key("ctrl+a")
        s.key("ctrl+c", settle=1.5)
        words = clipboard().strip()
        print(f"  link, {name}: copied {words!r}", flush=True)
        res[f"{name}: the copy"] = words == ("untouched" if name == "view only" else "Water the ferns on Monday")
        if name == "download":
            s.click_xy(*word)
            s.click_xy(*COLUMN_X)  # the Comments column: without it the Print page is as wide as that of the plain documents
            res["the print is from before the suggestions"] = printed("download") == papers["before"]
    s.sign_in("ada")
    res["the files are unchanged"] = all(d.file() == was[k] for k, d in docs.items())
    return res


def own(s, shot):
    d = Doc(s, "c497-own", "view")
    d.open("ada")
    res = {"marks while editing": d.marks() == ("editing", True)}
    s.click_text("mode:dropdown")
    time.sleep(0.6)
    shot("mode-box")
    s.click_text("mode:Viewing")
    time.sleep(1)
    res["Viewing: as if accepted"] = d.marks() == ("viewing", False)
    s.click_text("mode:dropdown")
    time.sleep(0.6)
    s.click_text("mode:Editing")
    time.sleep(1)
    res["Editing: marks again"] = d.marks() == ("editing", True)
    return res


PARTS = {"reader": reader, "history": history, "role": role, "viewer": viewer, "commenter": commenter, "link": link, "own": own}


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"
    names = [a for a in sys.argv[1:] if a in PARTS] or list(PARTS)
    print(f"SBK browser: {br}", flush=True)
    bad = 0
    for name in names:
        res = {}
        try:
            with Session(br, testn=None, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                res = PARTS[name](s, lambda n: s.shot(f"{br}-{n}"))
        except Exception as e:
            res["error"] = False
            print(f"  [{br} {name}] {type(e).__name__}: {re.sub(chr(10), ' ', str(e))[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        bad += not ok
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {name}: {res}", flush=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
