#!/usr/bin/env python3
"""Card 495 slice 1b1a, real input: what somebody who may only comment on a document is told, and what stays.
ada owns the document (a Word file), bob has the page.
  reader : bob comments on words in it and opens it again. WANTED: "Saved", no message, and the comment is there,
      on its words. A save the server refuses with 500, and one that never gets through, are said and tried again.
  writeropen : ada has it open, bob comments, ada types on. TODAY: her words go into a "(conflicted copy)" (that is
      a later slice's work). WANTED here: bob's comment is in the file, ada's words are in the copy.
  demoted / picture / blank / format : bob may change it and is made commenter while he types (or puts in a picture,
      only blank paragraphs, only bold). WANTED: it stays on his screen as "Not saved", also after the page has heard
      of his new role and after he comments, and the message says why and what to do; the file never changes.
      Opened again: he can comment, and that is saved.
  others : bob changes ada's comment and adds his own. WANTED: his own is saved, he is told that the other change is
      not, and the page doesn't say "Saved".
  noplace / leftout : bob comments, and the script adds to the server's real answer that its place couldn't be told,
      or that text was left out. WANTED: he is told; "Saved" only for the first.
  unsentreader / unsentwriter : what bob did without a connection is kept in the browser and sent after he opens the
      document again as a commenter. WANTED: his comment is saved; what he typed as a writer is refused, said, and stays.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import html, io, json, os, re, secrets, socket, sys, time, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["reader", "writeropen", "demoted", "picture", "blank", "format", "others", "noplace", "leftout", "unsentreader", "unsentwriter"]
WRITERS = ("demoted", "picture", "blank", "format", "unsentwriter")  # bob starts as "Can change"
PASSWORDS = {"ada": "adapassword", "bob": "bobspassword"}
J = {"content-type": "application/json"}
SAVES = re.compile(r"/api/files/[0-9a-f]+$")
WHY = "Not saved. You can only comment on this document now, so changes to it can't be saved. Copy what you typed, then load the page again."
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def word_file():
    """Written as Word does it: runs cut up by its spelling marks and session numbers, a heading, a table."""
    para = lambda *runs: '<w:p w:rsidR="00A1">' + '<w:proofErr w:type="spellStart"/>'.join(f'<w:r w:rsidRPr="00B{i}"><w:t xml:space="preserve">{t}</w:t></w:r>' for i, t in enumerate(runs)) + "</w:p>"  # noqa: E731
    cell = lambda t: f'<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{para(t)}</w:tc>'  # noqa: E731
    table = f'<w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr>{cell("Left")}{cell("Right")}</w:tr></w:tbl>'
    body = para("Sleep and ", "memory", " in students") + para("People forget less ", "when they sleep.") + "<w:p/>" + table + para("The last paragraph.")
    parts = {
        "[Content_Types].xml": '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'<w:document {W}><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in parts.items():
            z.writestr(name, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + text)
    return out.getvalue()


def part(b, name):
    """One part of a .docx ("" when it isn't there; raises when the file is not one)."""
    z = zipfile.ZipFile(io.BytesIO(b))
    return z.read(name).decode() if name in z.namelist() else ""


def words(xml):
    return html.unescape("".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", xml)))


def on(b, text):
    """The words the comment saying `text` is on ("" = it is there without a place, None = it isn't there)."""
    for i, body in re.findall(r'<w:comment [^>]*?w:id="(\d+)".*?>(.*?)</w:comment>', part(b, "word/comments.xml"), re.S):
        if text in words(body):
            m = re.search(rf'<w:commentRangeStart [^>]*w:id="{i}"/>(.*?)<w:commentRangeEnd [^>]*w:id="{i}"/>', part(b, "word/document.xml"), re.S)
            return words(m[1]) if m else ""
    return None


class Doc:
    """The document, bob's page (`page`), and what its saves meet on their way."""

    def __init__(self, s, case):
        self.s, self.res = s, {}
        self.puts = []       # (how the page says it was opened, the server's status) of every save
        self.meets = None    # None / "500" / "cut": what happens to a save
        self.adds = {}       # what the script adds to the server's answer to a save
        self.stem = f"c495-{case}-{secrets.token_hex(3)}"
        self.owner = s.pw.request.new_context()
        a = self.owner.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": PASSWORDS["ada"]}), headers=J)
        s.need(a.status == 200, "ada signed in", a.status)
        r = self.owner.post(f"{s.base}/api/files?folder=ada&name={self.stem}.docx", data=word_file())
        s.need(r.status == 201, "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        self.first = self.bytes()
        self.share("edit" if case in WRITERS else "comment")
        self.open()

    def share(self, role):
        r = self.owner.post(f"{self.s.base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {"bob": role}}), headers=J)
        self.s.need(r.status < 400, "shared with bob", (r.status, r.text()[:200]))

    def open(self):
        """The file in a new tab (a closed tab asks nothing)."""
        s = self.s
        if not s.pg.is_closed():
            s.pg.close(run_before_unload=False)
        s.pg = s.ctx.new_page()
        s.pg.route("**/api/files/*", self.meet)
        s.pg.route("**/api/share-notices*", lambda r: r.fulfill(status=200, body='{"notices":[]}', headers=J))  # "Ada shared ..." takes the message bar
        s.open("docs", path=f"/docs/?file={self.fid}&test")
        s.need(s.wait_for(lambda: self.shell().get("page") == "live" and self.shell().get("title"), 40), "opened")
        s.pg.wait_for_timeout(2500)  # the answer about his role

    def meet(self, route):
        r = route.request
        if r.method != "PUT" or not SAVES.search(r.url):
            return route.continue_()
        mode = r.headers.get("x-docs-mode")
        if self.meets == "cut":
            self.puts.append((mode, 0))
            return route.abort()
        if self.meets == "500":
            self.puts.append((mode, 500))
            return route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
        a = route.fetch()
        self.puts.append((mode, a.status))
        if self.adds and a.status == 200:
            return route.fulfill(response=a, body=json.dumps({**a.json(), **self.adds}))
        return route.fulfill(response=a)

    def shell(self):
        return self.s.snapshot("shell") or {}

    def text(self):
        return self.s.snapshot("text") or ""

    def bar(self):
        return ((self.s.snapshot() or {}).get("bar") or {}).get("text") or ""

    def saved(self):
        return self.shell().get("saved") == "saved" and not self.s.snapshot("dirty")

    def bytes(self):
        r = self.owner.get(f"{self.s.base}/api/files/{self.fid}")
        assert r.status == 200, f"the file: {r.status}"
        return r.body()

    def server(self):
        return words(part(self.bytes(), "word/document.xml"))

    def rows(self):
        return [f for f in self.owner.get(self.s.base + "/api/files").json()["files"] if self.stem in f["name"]]

    def click_page(self, down=120):
        r = (self.shell().get("pageRects") or [[200, 150, 800, 400]])[0]
        self.s.click_xy(r[0] + r[2] / 2, r[1] + down)

    def comment(self, text, letters=5):
        """With the keyboard: the first `letters` letters, Ctrl+Alt+M, the words, and a click on the page."""
        k = self.s.pg.keyboard
        self.click_page()
        self.s.hook("caret.docStart")
        for _ in range(letters):
            k.press("Shift+ArrowRight")
        k.press("Control+Alt+m")
        self.s.pg.wait_for_timeout(900)
        k.type(text, delay=30)
        self.s.pg.wait_for_timeout(300)
        self.click_page(500)

    def comes(self, fn, secs=40):
        return bool(self.s.wait_for(fn, secs, 0.3))


def reader(d):
    s = d.s
    d.comment("Which students?")
    d.res["saved, on its words"] = d.comes(lambda: on(d.bytes(), "Which students?") == "Sleep" and d.saved())
    d.res["said as a commenter"] = bool(d.puts) and all(p == ("comment", 200) for p in d.puts)
    d.res["an ordinary save says nothing"] = d.bar() == "" and not d.shell().get("notice")
    s.shot("reader-saved")
    d.open()
    d.res["there after a reload"] = d.comes(lambda: len(s.snapshot("balloons") or []) == 1, 10) and d.bar() == ""
    s.shot("reader-reloaded")
    # A save that fails, and one that never gets through: said, and tried again.
    d.meets = "500"
    d.comment("Second remark", 9)
    d.res["a failed save is said"] = d.comes(lambda: "disk full" in str(d.shell().get("saved")))
    d.meets = "cut"
    d.res["no answer: offline"] = d.comes(lambda: d.shell().get("saved") == "offline")
    d.meets = None
    d.res["then saved"] = d.comes(lambda: (on(d.bytes(), "Second remark") or "").startswith("Sleep") and d.saved(), 60)
    print("  second remark on:", repr(on(d.bytes(), "Second remark")), "| saves:", d.puts, flush=True)
    d.res["the text is untouched"] = d.server() == words(part(d.first, "word/document.xml"))
    # Smoke: the wheel still turns the page.
    y = d.shell()["pageRects"][0][1]
    s.pg.mouse.wheel(0, 300)
    s.pg.wait_for_timeout(800)
    d.res["smoke: the page scrolls"] = d.shell()["pageRects"][0][1] < y


def writeropen(d):
    s = d.s
    ctx = s.pg.context.browser.new_context(viewport={"width": 1280, "height": 800})
    a = ctx.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": PASSWORDS["ada"]}), headers=J)
    s.need(a.status == 200, "ada's page is signed in", a.status)
    modes, bobs = [], s.pg
    pg = ctx.new_page()
    pg.on("request", lambda r: modes.append(r.headers.get("x-docs-mode")) if r.method == "PUT" and SAVES.search(r.url) else None)
    s.pg = pg
    s.open("docs", path=f"/docs/?file={d.fid}&test")
    s.need(d.comes(lambda: d.shell().get("page") == "live" and "memory" in d.text()), "ada has it open")
    pg.wait_for_timeout(2500)
    s.pg = bobs
    d.comment("Which students?")
    d.res["bob's comment is saved"] = d.comes(lambda: on(d.bytes(), "Which students?") == "Sleep" and d.saved())
    s.pg = pg
    d.click_page()
    pg.keyboard.press("Control+End")
    pg.keyboard.type(" ADAWORDS", delay=30)
    d.res["TODAY: a conflicted copy"] = d.comes(lambda: len(d.rows()) == 2)
    d.res["bob's comment stays in the file"] = on(d.bytes(), "Which students?") == "Sleep"
    d.res["ada says edit"] = bool(modes) and set(modes) == {"edit"}
    pg.wait_for_timeout(1500)
    print("  ada reads:", d.shell().get("notice"), "| bar:", d.bar(), "| files:", [f["name"] for f in d.rows()], flush=True)
    s.shot("writeropen-ada")
    s.pg = bobs


def demoted(d):
    """demoted, picture, blank, format."""
    s, case, k = d.s, d.stem.split("-")[1], d.s.pg.keyboard
    with s.setup():
        d.click_page()
        k.press("Control+End")
        k.type(" BEFORE", delay=30)
        s.need(d.comes(lambda: "BEFORE" in d.server() and d.saved()), "control: what he types is saved")
        s.need({m for m, _ in d.puts} <= {"edit", None}, "a writer's page", d.puts)
        if case == "demoted":
            k.type(" HALFWAY", delay=30)
    d.share("comment")
    start, n = d.bytes(), len(d.puts)
    if case == "demoted":
        k.type(" AFTERWARDS", delay=30)
    elif case == "blank":
        k.press("Enter")
        k.press("Enter")
    elif case == "format":
        k.press("Control+Shift+ArrowLeft")
        k.press("Control+b")
    else:
        s.hook("insert.picture", width=100, data="iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAQ0lEQVR4nO3PQQ0AIBDAMMC/5+ECkHQV0LszVgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAADwN1kQAAEVb1GxAAAAAElFTkSuQmCC")
    d.res["a save was refused"] = d.comes(lambda: len(d.puts) > n and d.puts[-1][1] == 403, 30)
    d.res["he reads why and what to do"] = d.comes(lambda: d.bar() == WHY, 10)
    s.shot(f"{case}-told")
    d.res["the page has heard of his role"] = d.comes(lambda: d.shell().get("commentOnly") is True, 20)
    states = []
    d.comment("A later remark")
    for _ in range(30):
        states.append(d.shell().get("saved"))
        s.pg.wait_for_timeout(300)
    d.res["still said as opened: edit"] = {m for m, _ in d.puts} == {"edit"} and {c for _, c in d.puts[n:]} == {403}
    d.res["a comment later doesn't make it Saved"] = "saved" not in states and str(states[-1]).startswith("failed: Not saved")
    d.res["the message stays"] = d.bar() == WHY
    if case == "demoted":
        d.res["his words are on the screen"] = "HALFWAY AFTERWARDS" in d.text()
    d.res["the file is as it was"] = d.bytes() == start
    s.shot(f"{case}-later")
    print("  saves:", d.puts, "| states:", sorted(set(map(str, states))), flush=True)
    d.puts = []
    d.open()
    d.res["opened again: no message"] = d.bar() == "" and "AFTERWARDS" not in d.text()
    d.comment("Now a reader")
    d.res["and his comment is saved"] = d.comes(lambda: on(d.bytes(), "Now a reader") == "Sleep" and d.saved()) and {m for m, _ in d.puts} == {"comment"}


def others(d):
    s = d.s
    with s.setup():
        # ada's comment, made in a page of hers.
        ctx = s.pg.context.browser.new_context(viewport={"width": 1280, "height": 800})
        ctx.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": PASSWORDS["ada"]}), headers=J)
        bobs, s.pg = s.pg, ctx.new_page()
        s.open("docs", path=f"/docs/?file={d.fid}&test")
        s.need(d.comes(lambda: d.shell().get("page") == "live" and "memory" in d.text()), "ada has it open")
        d.comment("Adas remark")
        s.need(d.comes(lambda: on(d.bytes(), "Adas remark") == "Sleep" and d.saved()), "ada's comment is in the file")
        s.pg.close()
        s.pg = bobs
        d.open()
        hers = (s.snapshot("balloons") or [{}])[0].get("id")
        s.need(hers is not None, "it shows for bob")
    d.meets = "500"  # so that both go in one save
    s.hook("review.editComment", id=hers, text="Bobs version")
    d.comment("Bobs own", 9)
    d.comes(lambda: any(c == 500 for _, c in d.puts), 20)
    d.meets = None
    d.res["his own is saved"] = d.comes(lambda: (on(d.bytes(), "Bobs own") or "").startswith("Sleep"))
    print("  his own on:", repr(on(d.bytes(), "Bobs own")), flush=True)
    d.res["ada's is as she wrote it"] = on(d.bytes(), "Adas remark") == "Sleep" and on(d.bytes(), "Bobs version") is None
    want = "Not saved: a change to a comment. You can only change your own comments. Load the page again to go on."
    d.res["he is told"] = d.comes(lambda: d.bar() == want, 10)
    s.pg.wait_for_timeout(3000)
    d.res["never Saved"] = d.shell().get("saved") == "failed: " + want
    print("  bar:", repr(d.bar()), "| saved:", d.shell().get("saved"), "| saves:", d.puts, flush=True)
    s.shot("others-told")


def noplace(d):
    """noplace, leftout."""
    s, text = d.s, "leftout" in d.stem
    d.adds = {"left_out": {"text": True, "deleted": [], "changed": [], "resolved": []}} if text else {"no_place": [0]}
    d.comment("A remark")
    want = "Not saved: what you changed in the text. You can only comment on this document. Copy what you typed, then load the page again." if text else "Your comment is saved, but its place in the text couldn't be found. It stays in the Comments panel."
    d.res["he is told"] = d.comes(lambda: d.bar() == want)
    s.pg.wait_for_timeout(3000)
    d.res["the comment is in the file"] = on(d.bytes(), "A remark") == "Sleep"
    d.res["Saved or not"] = d.shell().get("saved") == ("failed: " + want if text else "saved")
    s.shot("leftout-told" if text else "noplace-told")
    d.adds = {}
    n = len(d.puts)
    d.comment("Another", 9)
    d.res["the next save"] = d.comes(lambda: on(d.bytes(), "Another") is not None and d.saved()) and d.bar() == ("" if text else want)
    print("  then:", d.puts[n:], d.shell().get("saved"), repr(d.bar()), flush=True)


def unsent(d):
    """unsentreader, unsentwriter."""
    s, writer = d.s, "writer" in d.stem
    with s.setup():
        d.meets = "cut"
        if writer:
            d.click_page()
            s.pg.keyboard.press("Control+End")
            s.pg.keyboard.type(" OFFLINEWORDS", delay=30)
        else:
            d.comment("Offline remark")
        s.need(d.comes(lambda: d.shell().get("saved") == "offline"), "offline")
        s.pg.wait_for_timeout(3000)
        d.meets = None
        d.share("comment")
        d.puts = []
        d.open()
        s.need(d.comes(lambda: d.shell().get("unsent")), "the bar offers it")
    s.click_text("save:unsent-send")
    if writer:
        d.res["refused, and said"] = d.comes(lambda: d.puts == [("edit", 403)] and d.bar() == WHY, 20)
        d.res["his words are on the screen"] = "OFFLINEWORDS" in d.text() and "OFFLINEWORDS" not in d.server()
    else:
        d.res["his comment is saved"] = d.comes(lambda: on(d.bytes(), "Offline remark") == "Sleep" and d.saved()) and d.puts[0] == ("comment", 200)
        d.res["nothing said"] = d.bar() == ""
    print("  saves:", d.puts, "| bar:", repr(d.bar()), flush=True)
    s.shot(f"unsent-{'writer' if writer else 'reader'}")


def over_http(base):
    """The test server by the machine's own address: plain http as in the house, which `localhost` is not."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as k:
        k.connect(("10.255.255.255", 1))  # sends nothing
        return f"http://{k.getsockname()[0]}:{base.rsplit(':', 1)[1]}"


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    run = {"reader": reader, "writeropen": writeropen, "others": others, "noplace": noplace, "leftout": noplace, "unsentreader": unsent, "unsentwriter": unsent}
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.base = over_http(os.environ["SBK_BASE"])
                    s.sign_in("bob", PASSWORDS["bob"])
                    d = Doc(s, case)
                    s.need(s.pg.evaluate("window.isSecureContext") is False, "plain http")
                res = d.res
                run.get(case, demoted)(d)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
        time.sleep(1)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
