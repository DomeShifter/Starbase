#!/usr/bin/env python3
"""Card 495 slice 1b2, real input: ada writes in a document, bob, who may only comment, comments on it meanwhile.
WANTED: one document with her words and his comment, on its words; no "(conflicted copy)"; her page stays as it is
(not loaded again, the caret where it was), and Undo and Redo of her words keep his comment.
  later : bob comments, then ada types on.
  between : ada types without a stop, bob comments twice in that time.
  answers : ada comments, bob answers that and deletes a comment of his own; ada types on and undoes.
  typing : bob's comment lands while ada types in the same paragraph and doesn't stop: every letter is there, in
    order, and the comment is on her page within seconds; Undo and Redo keep it.
  resolve : bob answers his comment and resolves it.
  offline : ada's page is offline while he comments; then the same save is sent again.
  offlinemore : she writes on while offline. No try had an answer, so nobody knows which of them the server has.
    WANTED: a "(conflicted copy)" with all her words, his comment in the document.
  lost : her save is stored and its answer lost, he comments, she adds a comment. WANTED: a copy that has it.
  text : somebody else changes the TEXT: a "(conflicted copy)", as ever, and nobody's words are lost.
  killed : her save is refused for his comment while her tab is in the background (nothing is drawn there), and the
    tab dies. WANTED: her words are offered when she opens the document again, and Send saves them.
  killedolder : the same with an older version on her page.
  noroom : the same, and the browser's store is full. WANTED: a "(conflicted copy)" at once, as before 1b2.
  noroomlater : the store is full too, and the tab goes to the background when his comment waits already. WANTED: the same.
  reworded : one person in two tabs gives one comment other words in each. WANTED: a copy; both wordings are there.
  older, restore : his comment waits for her mouse button; she looks at an older version and goes back (or restores
    it). WANTED: back: one document with both; restored: her words in a copy, nothing lost.
  demoted : his comment waits; she may only view from now on. WANTED: the file is as he left it, her words stay in
    her browser.
Card 683, the other way round: ada's save is there first, and bob's comments are refused as the file is newer. WANTED:
nothing he wrote is lost, his page isn't read again over it, and her words stay in the file.
  hiswords : two comments refused: on his page, kept in the browser. Then the whole way he is told: load the page
    again, Send (refused, still kept), copy with Ctrl+C, load again, Discard, paste into a new comment.
  hisreply : a comment of his is refused while he is in the middle of a reply: the reply goes on.
  hisnoroom : the browser's store is full: he is told that not all of it is kept.
  renumbered : a save of his is taken with "open it again" while he is in the middle of a reply: that waits for it.
  FAIL before card 683: his page was read again at once, and the words were gone.
FAILS without slice 1b2 (all but "text", "offlinemore" and "lost"): every such save makes a "(conflicted copy)".
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import base64, html, io, json, os, re, secrets, socket, sys, time, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["later", "between", "answers", "typing", "resolve", "offline", "offlinemore", "lost", "text", "killed", "killedolder", "noroom", "noroomlater", "reworded", "older", "restore", "demoted", "hiswords", "hisreply", "hisnoroom", "renumbered", "hislost", "hislater", "hissend"]
PASSWORDS = {"ada": "adapassword", "bob": "bobspassword"}
J = {"content-type": "application/json"}
# As in card546-docs-offline-truth-input.py: to the last character.
FILL = """(()=>{let n=0,s=1048576,why='';while(s>=1){try{localStorage.setItem('zz'+n+'_'+s,'x'.repeat(s));n++}catch(e){why=e.name;s=s>>1}}return why})()"""
COPIES = "Object.keys(localStorage).filter(k=>k.startsWith('starbase.unsent.')).length"
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def word_file():
    """Written as Word does it: runs cut up by its spelling marks and session numbers, a heading, a table."""
    para = lambda *runs: '<w:p w:rsidR="00A1">' + '<w:proofErr w:type="spellStart"/>'.join(f'<w:r w:rsidRPr="00B{i}"><w:t xml:space="preserve">{t}</w:t></w:r>' for i, t in enumerate(runs)) + "</w:p>"  # noqa: E731
    cell = lambda t: f'<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{para(t)}</w:tc>'  # noqa: E731
    table = f'<w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr>{cell("Left")}{cell("Right")}</w:tr></w:tbl>'
    body = para("Sleep and ", "memory", " in students") + para("People forget less ", "when they sleep.") + "<w:p/>" + table + para("The last paragraph.")
    parts = {
        "[Content_Types].xml": '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="word/document.xml"/></Relationships>',
        # As every file of Word has: with no relationships at all, a file with a comment counts as another document.
        "word/_rels/document.xml.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE}/styles" Target="styles.xml"/></Relationships>',
        "word/styles.xml": f'<w:styles {W}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>',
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


def times(b, text):
    """How many comments of the file say `text`."""
    return sum(text in words(body) for body in re.findall(r"<w:comment [^>]*>(.*?)</w:comment>", part(b, "word/comments.xml"), re.S))


class Page:
    """One person's page with the document."""

    def __init__(self, s, who, ctx, fid):
        self.s, self.who, self.ctx, self.pg = s, who, ctx, ctx.new_page()
        self.pg.route("**/api/share-notices*", lambda r: r.fulfill(status=200, body='{"notices":[]}', headers=J))  # "Ada shared ..." takes the message bar
        self.pg.on("console", lambda m: print(f"  {who}'s page: {m.text[:300]}", flush=True) if "not only comments" in m.text else None)
        self.front()
        s.open("docs", path=f"/docs/?file={fid}&test")
        s.need(s.wait_for(lambda: self.shell().get("page") == "live" and self.shell().get("title"), 40), f"{who} has it open")
        self.pg.wait_for_timeout(2500)  # the answer about the role
        self.pg.evaluate("window.samePage = true")

    def front(self):
        self.s.pg = self.pg
        self.pg.bring_to_front()

    def shell(self):
        return self.s.snapshot("shell") or {}

    def saved(self):
        self.front()
        return self.shell().get("saved") == "saved" and not self.s.snapshot("dirty")

    def says(self):
        self.front()
        return {"saved": self.shell().get("saved"), "notice": self.shell().get("notice"), "bar": ((self.s.snapshot() or {}).get("bar") or {}).get("text")}

    def click_page(self, down=120):
        r = (self.shell().get("pageRects") or [[200, 150, 800, 400]])[0]
        self.s.click_xy(r[0] + r[2] / 2, r[1] + down)

    def comment(self, text, letters=5):
        """With the keyboard: the first `letters` letters, Ctrl+Alt+M, the words, and a click on the page."""
        self.front()
        k = self.pg.keyboard
        self.click_page()
        self.s.hook("caret.docStart")
        for _ in range(letters):
            k.press("Shift+ArrowRight")
        k.press("Control+Alt+m")
        self.pg.wait_for_timeout(900)
        k.type(text, delay=30)
        self.pg.wait_for_timeout(300)
        self.click_page(500)

    def type(self, text):
        self.front()
        self.pg.keyboard.type(text, delay=40)


class Two:
    """The document of ada (a Word file), her page and bob's."""

    def __init__(self, s, case):
        self.s, self.res = s, {}
        self.stem = f"c495-{case}-{secrets.token_hex(3)}"
        self.owner = s.pw.request.new_context()
        a = self.owner.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": PASSWORDS["ada"]}), headers=J)
        s.need(a.status == 200, "ada signed in", a.status)
        r = self.owner.post(f"{s.base}/api/files?folder=ada&name={self.stem}.docx", data=word_file())
        s.need(r.status == 201, "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        r = self.owner.post(f"{s.base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {"bob": "comment"}}), headers=J)
        s.need(r.status < 400, "shared with bob", (r.status, r.text()[:200]))
        ctx = s.pg.context.browser.new_context(viewport={"width": 1280, "height": 800})
        a = ctx.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": PASSWORDS["ada"]}), headers=J)
        s.need(a.status == 200, "ada's page is signed in", a.status)
        self.bob, self.ada = Page(s, "bob", s.pg.context, self.fid), Page(s, "ada", ctx, self.fid)

    def comes(self, fn, secs=40):
        return bool(self.s.wait_for(fn, secs, 0.3))

    def bytes(self):
        r = self.owner.get(f"{self.s.base}/api/files/{self.fid}")
        assert r.status == 200, f"the file: {r.status}"
        return r.body()

    def text(self):
        return words(part(self.bytes(), "word/document.xml"))

    def files(self):
        return [f["name"] for f in self.owner.get(self.s.base + "/api/files").json()["files"] if self.stem in f["name"]]

    def bob_reads_again(self):
        self.bob.pg.close(run_before_unload=False)
        self.bob = Page(self.s, "bob", self.bob.ctx, self.fid)

    def bob_reads(self):
        """His page is of before her last save: he loads the file as it is now. The server takes what a commenter does only on
        the newest version. The numbers of the comments on his page."""
        self.bob_reads_again()
        ids = [c["id"] for c in self.s.snapshot("balloons") or [] if "id" in c]
        self.s.need(bool(ids), "bob's page shows his comment")
        return ids

    def bob_says(self, text, letters=5):
        there = lambda: on(self.bytes(), text) is not None  # noqa: E731
        self.bob.comment(text, letters)
        # A commenter whose page is of before her save is told to load it again; and again when she saved just as his
        # page was read.
        for _ in range(3):
            if not self.s.wait_for(lambda: there() or "load the page again" in (self.bob.says()["bar"] or ""), 15, 0.3) or there():
                break
            print("  bob is asked to load the page again and add it there, and does:", text, flush=True)
            self.bob_reads_again()
            if self.s.wait_for(lambda: self.bob.shell().get("unsent"), 5, 0.3):
                self.s.click_text("save:unsent-discard")
            self.bob.comment(text, letters)
            self.s.wait_for(there, 6, 0.3)
        self.s.need(self.comes(there), f"bob's comment is in the file: {text}", self.bob.says())

    def caret_after_memory(self):
        """Ada's caret in the middle of the text, right after "memory"."""
        self.ada.front()
        self.ada.click_page()
        self.s.hook("select.text", text="memory")
        self.ada.pg.keyboard.press("ArrowRight")  # not counted from the start: a comment's ends count as steps

    def wanted(self, text, comments):
        """What must hold in the end: her words, where she wrote them, and his comments in one file."""
        s, r = self.s, self.res
        r["her words are in the document"] = self.comes(lambda: text in self.text())
        r["one document, no copy"] = self.files() == [f"{self.stem}.docx"]
        for says, words_on in comments.items():
            r[f"comment: {says}"] = (on(self.bytes(), says) or "").startswith(words_on)
            r[f"once in the file: {says}"] = times(self.bytes(), says) == 1
        r["her page says Saved"] = self.comes(self.ada.saved)
        r["still the same page"] = self.ada.pg.evaluate("window.samePage === true")
        r["his comments are on her page"] = self.comes(lambda: len(s.snapshot("balloons") or []) >= 1, 10)
        print("  text:", repr(self.text()[:120]), "| files:", self.files(), "| ada reads:", self.ada.says(), flush=True)

    def undo_redo(self, text, comments):
        """All her undo steps back and forth, each end saved: his comments stay."""
        k = self.ada.pg.keyboard
        self.ada.front()
        for _ in range(12):
            k.press("Control+z")
        self.res["undone and saved"] = self.comes(lambda: "ADA" not in self.text())
        self.res["his comments after Undo"] = all((on(self.bytes(), c) or "").startswith(w) for c, w in comments.items())
        for _ in range(12):
            k.press("Control+y")
        self.res["redone and saved"] = self.comes(lambda: text in self.text())
        self.res["his comments after Redo"] = all((on(self.bytes(), c) or "").startswith(w) for c, w in comments.items())
        self.res["each once after Undo and Redo"] = all(times(self.bytes(), c) == 1 for c in comments)
        self.res["still one document"] = len(self.files()) == 1


def later(d):
    d.caret_after_memory()
    d.ada.type(" ADAONE")
    d.s.need(d.comes(lambda: "memory ADAONE in" in d.text()), "control: ada's words are saved")
    d.bob.pg.wait_for_timeout(500)
    # Bob's page has the older text: he loads the new one, as a reader does.
    d.bob.pg.close(run_before_unload=False)
    d.bob = Page(d.s, "bob", d.bob.ctx, d.fid)
    d.bob_says("Which students?")
    d.ada.type(" ADATWO")
    d.wanted("memory ADAONE ADATWO in", {"Which students?": "Sleep"})
    d.s.shot("later-ada")
    d.undo_redo("memory ADAONE ADATWO in", {"Which students?": "Sleep"})


def between(d):
    d.caret_after_memory()
    d.bob_says("First remark")
    for i in range(6):
        d.ada.type(f" ADA{i}")
        if i == 2:
            d.bob_says("Second remark", 9)
    d.wanted("memory ADA0 ADA1 ADA2 ADA3 ADA4 ADA5 in", {"First remark": "Sleep", "Second remark": "Sleep"})
    d.s.shot("between-ada")


def answers(d):
    d.bob_says("Forget this one", 9)
    d.ada.front()
    d.ada.pg.reload()
    d.s.need(d.comes(lambda: d.ada.shell().get("page") == "live" and d.ada.shell().get("title")), "ada loaded his comment")
    d.ada.pg.wait_for_timeout(2500)
    d.ada.pg.evaluate("window.samePage = true")
    d.caret_after_memory()
    ids = [c["id"] for c in d.s.snapshot("balloons") or [] if "id" in c]
    print("  ids on ada's page:", ids, flush=True)
    d.bob.front()
    d.s.need(bool(ids), "ada's page shows his comment")
    # His page may know it by another number than the file: the server numbers a commenter's comments.
    ids = [c["id"] for c in d.s.snapshot("balloons") or [] if "id" in c]
    d.s.need(bool(ids), "bob's page shows his comment")
    d.s.hook("review.reply", id=ids[0], text="An answer")
    d.s.need(d.comes(lambda: on(d.bytes(), "An answer") is not None), "the answer is in the file")
    d.ada.type(" ADAONE")
    d.wanted("memory ADAONE in", {"Forget this one": "Sleep"})
    d.res["the answer is there"] = times(d.bytes(), "An answer") == 1
    ids = d.bob_reads()
    d.s.hook("review.deleteComment", id=ids[0])
    d.s.need(d.comes(lambda: on(d.bytes(), "Forget this one") is None), "bob deleted his comment")
    d.ada.type(" ADATWO")
    d.res["her next words"] = d.comes(lambda: "memory ADAONE ADATWO in" in d.text())
    d.res["deleted stays deleted"] = on(d.bytes(), "Forget this one") is None
    d.undo_redo("memory ADAONE ADATWO in", {})
    d.res["Undo didn't bring it back"] = on(d.bytes(), "Forget this one") is None


def typing(d):
    d.caret_after_memory()
    d.ada.type(" ADA")
    d.s.need(d.comes(lambda: "memory ADA in" in d.text()), "control: ada's words are saved")
    d.bob.pg.close(run_before_unload=False)  # the server takes his comment only on the newest version
    d.bob = Page(d.s, "bob", d.bob.ctx, d.fid)
    # His save is held on its way until she types: a page in the background may not save at all.
    held = []
    d.bob.pg.route("**/api/files/*", lambda r: held.append(r) if r.request.method == "PUT" else r.continue_())
    d.bob.comment("While she types")
    d.s.need(d.comes(lambda: held or d.bob.pg.wait_for_timeout(50)), "bob's save is on its way")
    d.ada.front()
    word, seen, began = "abcdefghij" * 16, None, time.monotonic()
    for i in range(0, len(word), 4):
        d.ada.pg.keyboard.type(word[i:i + 4], delay=90)
        if i == 0:  # before her page saves this
            d.bob.pg.on("response", lambda r: print("  bob's save:", r.status, flush=True) if r.request.method == "PUT" else None)
            held.pop(0).continue_()
            d.bob.pg.unroute("**/api/files/*")
        if seen is None and d.s.snapshot("balloons"):
            seen = time.monotonic() - began
    print(f"  typed for {time.monotonic() - began:.1f} s; his comment was on her page after {seen and round(seen, 1)} s", flush=True)
    d.s.need(d.comes(lambda: on(d.bytes(), "While she types") is not None or len(d.files()) > 1), "control: bob's comment reached the file")
    d.res["his comment came while she typed"] = seen is not None
    d.wanted(f"memory ADA{word} in", {"While she types": "Sleep"})
    d.s.shot("typing-ada")
    d.undo_redo(f"memory ADA{word} in", {"While she types": "Sleep"})


def resolve(d):
    d.bob_says("Is this right?")
    d.caret_after_memory()
    d.ada.type(" ADAONE")
    d.wanted("memory ADAONE in", {"Is this right?": "Sleep"})
    ids = d.bob_reads()
    d.s.hook("review.reply", id=ids[0], text="It is")
    d.s.hook("review.resolveComment", id=ids[0], value=True)
    done = lambda: 'w15:done="1"' in part(d.bytes(), "word/commentsExtended.xml")  # noqa: E731
    d.s.need(d.comes(lambda: done() and on(d.bytes(), "It is") is not None), "answered and resolved in the file")
    d.ada.type(" ADATWO")
    d.res["her next words"] = d.comes(lambda: "memory ADAONE ADATWO in" in d.text())
    d.res["still resolved"] = done()
    d.res["the answer is there"] = times(d.bytes(), "It is") == 1 and times(d.bytes(), "Is this right?") == 1
    d.res["one document"] = len(d.files()) == 1


def goes_offline(d):
    d.caret_after_memory()
    d.ada.ctx.set_offline(True)
    d.ada.type(" ADAONE")
    d.res["her page says Offline"] = d.comes(lambda: d.ada.says()["saved"] == "offline", 30)
    d.bob_says("Meanwhile")


def offline(d):
    goes_offline(d)
    d.ada.ctx.set_offline(False)
    d.wanted("memory ADAONE in", {"Meanwhile": "Sleep"})
    d.undo_redo("memory ADAONE in", {"Meanwhile": "Sleep"})


def in_a_copy(d, text, comments):
    """Her words and comments are in a copy, and his comment in the document, each once."""
    s = d.s
    d.res["a copy"] = d.comes(lambda: len(d.files()) == 2)
    d.res["it is said"] = "conflicted copy" in (d.ada.says()["notice"] or "")
    d.res["her page says Saved"] = d.comes(d.ada.saved)
    mine = [f for f in d.owner.get(s.base + "/api/files").json()["files"] if d.stem in f["name"] and f["id"] != d.fid]
    copy = lambda: d.owner.get(f"{s.base}/api/files/{mine[0]['id']}").body() if mine else word_file()  # noqa: E731
    d.res["her words are in the copy"] = d.comes(lambda: text in words(part(copy(), "word/document.xml")))
    for says in comments:
        d.res[f"once in the copy: {says}"] = d.comes(lambda: times(copy(), says) == 1)  # noqa: B023
    d.res["his comment, once in the document"] = times(d.bytes(), "Meanwhile") == 1
    print("  files:", d.files(), "| ada reads:", d.ada.says(), flush=True)


def offlinemore(d):
    goes_offline(d)
    d.ada.type(" ADATWO")
    d.ada.pg.wait_for_timeout(3000)
    d.ada.ctx.set_offline(False)
    in_a_copy(d, "memory ADAONE ADATWO in", [])


def lost(d):
    """The server stores her save, and the answer never comes."""
    pg, gone = d.ada.pg, []
    d.caret_after_memory()

    def swallow(route):
        if route.request.method != "PUT":
            route.continue_()
        elif gone:
            route.abort()  # no try reaches the server until bob has commented
        else:
            gone.append(route.fetch().status)
            route.abort()

    pg.route(f"**/api/files/{d.fid}", swallow)
    d.ada.type(" ADAONE")
    d.s.need(d.comes(lambda: gone == [200] and "memory ADAONE in" in d.text()), "her save is stored, its answer is lost", gone)
    d.bob_reads_again()
    d.bob_says("Meanwhile")
    d.ada.comment("Her remark", 9)
    d.ada.pg.wait_for_timeout(3000)
    pg.unroute(f"**/api/files/{d.fid}")
    in_a_copy(d, "memory ADAONE in", ["Her remark"])
    d.res["her remark is still on her page"] = len(d.s.snapshot("balloons") or []) >= 1


def text(d):
    d.caret_after_memory()
    r = d.owner.get(f"{d.s.base}/api/files/{d.fid}")
    out = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(r.body())) as old, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as new:
        for name in old.namelist():
            new.writestr(name, old.read(name).replace(b"The last paragraph.", b"THEIRS at the end."))
    put = d.owner.put(f"{d.s.base}/api/files/{d.fid}", data=out.getvalue(), headers={"If-Match": r.headers["etag"]})
    d.s.need(put.status == 200, "the text was changed elsewhere", (put.status, put.text()[:200]))
    d.ada.type(" ADAONE")
    d.res["a copy"] = d.comes(lambda: len(d.files()) == 2)
    d.res["their words are untouched"] = "THEIRS at the end." in d.text() and "ADA" not in d.text()
    d.res["her page says Saved"] = d.comes(d.ada.saved)
    mine = [f for f in d.owner.get(d.s.base + "/api/files").json()["files"] if d.stem in f["name"] and f["id"] != d.fid]
    copy = d.owner.get(f"{d.s.base}/api/files/{mine[0]['id']}").body() if mine else b""
    d.res["her words are in the copy"] = bool(copy) and "memory ADAONE in" in words(part(copy, "word/document.xml"))
    print("  files:", d.files(), "| ada reads:", d.ada.says(), flush=True)


def background(d):
    """Ada's tab goes behind another one of her window and is frozen there, as browsers do to save memory: no frames, and
    no timers (with those alone the page's logic goes on). Under Playwright no tab is ever hidden, so by hand."""
    pg = d.ada.pg
    front = d.ada.ctx.new_page()
    front.goto("about:blank")
    front.bring_to_front()
    front.wait_for_timeout(1000)
    pg.evaluate("""() => { Object.defineProperty(document, 'hidden', { get: () => true });
            Object.defineProperty(document, 'visibilityState', { get: () => 'hidden' }); window.requestAnimationFrame = () => 0;
            window.setTimeout = () => 0 }""")
    d.s.need(pg.evaluate("document.hidden"), "her tab is in the background")
    return front


def refused_out_of_sight(d, meanwhile=None):
    """Her save is held on its way, his comment gets into the file, her tab goes to the background, and only then the
    server answers: refused. Returns the other tab of her window."""
    pg, held, got = d.ada.pg, [], []
    d.caret_after_memory()
    pg.route(f"**/api/files/{d.fid}", lambda r: held.append(r) if r.request.method == "PUT" else r.continue_())
    d.ada.type(" ADAONE")
    d.s.need(d.comes(lambda: held), "her save is on its way")
    if meanwhile:
        meanwhile()
    d.bob_says("Meanwhile")
    front = background(d)
    pg.on("response", lambda r: got.append((r.request.method, r.status)) if "/api/files" in r.url else None)
    pg.unroute(f"**/api/files/{d.fid}")
    held.pop(0).continue_()
    d.s.need(d.s.wait_for(lambda: front.wait_for_timeout(50) or ("PUT", 409) in got, 20, 0.2), "her save was refused", got)
    front.wait_for_timeout(3000)
    print("  answers:", got, "| kept copies:", pg.evaluate(COPIES), "| files:", d.files(), flush=True)
    return front


def her_words_after(d, front):
    """The tab dies without a word; she opens the document again and presses Send."""
    s = d.s
    s.need("ADAONE" not in d.text(), "control: her words are not in the file")
    d.ada.pg.close(run_before_unload=False)
    d.ada = Page(s, "ada", d.ada.ctx, d.fid)
    d.res["her words are offered"] = d.comes(lambda: d.ada.shell().get("unsent"), 15)
    if not d.res["her words are offered"]:
        return
    s.click_text("save:unsent-send")
    d.res["Send saves them"] = d.comes(lambda: any("ADAONE" in t for t in all_words(d)), 40)
    d.res["his comment is in the file"] = on(d.bytes(), "Meanwhile") is not None
    d.res["nothing left in the browser"] = d.comes(lambda: d.ada.pg.evaluate(COPIES) == 0, 10)


def all_words(d):
    """The text of the document and of every copy of it."""
    rows = [f for f in d.owner.get(d.s.base + "/api/files").json()["files"] if d.stem in f["name"]]
    return [words(part(d.owner.get(f"{d.s.base}/api/files/{f['id']}").body(), "word/document.xml")) for f in rows]


def killed(d):
    her_words_after(d, refused_out_of_sight(d))


def look_at_oldest(d):
    s = d.s
    s.hook("stardocs.versionHistory")
    rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
    s.need(s.wait_for(rows, 20, 0.2), "older versions are listed")
    s.click_text(rows()[-1])
    s.need(s.wait_for(lambda: d.ada.shell().get("page") == "older", 20, 0.2), "an older version shows")


def older_version(d):
    """The document gets one: the same file saved once more."""
    r = d.owner.get(f"{d.s.base}/api/files/{d.fid}")
    put = d.owner.put(f"{d.s.base}/api/files/{d.fid}", data=r.body(), headers={"If-Match": r.headers["etag"]})
    d.s.need(put.status == 200, "a second version", put.status)
    for p in (d.ada, d.bob):
        p.front()
        p.pg.reload()
        d.s.need(d.comes(lambda: p.shell().get("page") == "live" and p.shell().get("title")), f"{p.who} has it open")  # noqa: B023
        p.pg.wait_for_timeout(2500)
        p.pg.evaluate("window.samePage = true")


def killedolder(d):
    older_version(d)
    her_words_after(d, refused_out_of_sight(d, lambda: look_at_oldest(d)))


def noroom(d):
    d.ada.front()
    print("  the store refuses with", d.ada.pg.evaluate(FILL), flush=True)
    refused_out_of_sight(d)
    d.res["nothing could be kept"] = d.ada.pg.evaluate(COPIES) == 0
    d.res["a copy with her words, the tab still in the background"] = any("ADAONE" in t for t in all_words(d)) and len(d.files()) == 2
    d.res["his comment is in the file"] = on(d.bytes(), "Meanwhile") is not None


def noroomlater(d):
    """The newer file is here and waits for her mouse button; only then the tab goes to the background."""
    d.ada.front()
    print("  the store refuses with", d.ada.pg.evaluate(FILL), flush=True)
    pg = his_comment_waits(d)
    d.res["nothing could be kept"] = pg.evaluate(COPIES) == 0
    front = background(d)
    pg.evaluate("document.dispatchEvent(new Event('visibilitychange'))")
    d.s.wait_for(lambda: front.wait_for_timeout(50) or len(d.files()) == 2, 20, 0.2)
    d.res["a copy with her words, the tab still in the background"] = any("ADAONE" in t for t in all_words(d)) and len(d.files()) == 2
    d.res["his comment, once in the document"] = times(d.bytes(), "Meanwhile") == 1 and "ADAONE" not in d.text()


def reworded(d):
    s = d.s
    d.ada.comment("The old words")
    s.need(d.comes(lambda: on(d.bytes(), "The old words") is not None), "her comment is in the file")
    s.need(d.comes(d.ada.saved), "saved")
    other, first = Page(s, "ada", d.ada.ctx, d.fid), d.ada
    ids = [c["id"] for c in s.snapshot("balloons") or [] if "id" in c]
    s.need(bool(ids), "her second tab shows it")
    first.front()
    mine = [c["id"] for c in s.snapshot("balloons") or [] if "id" in c]
    other.front()
    s.hook("review.editComment", id=ids[0], text="Words of the second tab")
    s.need(d.comes(lambda: on(d.bytes(), "Words of the second tab") is not None), "the second tab's words are in the file")
    first.front()
    got = []
    first.pg.on("response", lambda r: got.append((r.request.method, r.status)) if f"/api/files/{d.fid}" in r.url else None)
    s.hook("review.editComment", id=mine[0], text="Words of the first tab")
    d.res["a copy"] = d.comes(lambda: len(d.files()) == 2)
    print("  the first tab reads:", first.says(), "| answers:", got, flush=True)
    d.res["the second tab's words are in the file"] = on(d.bytes(), "Words of the second tab") is not None
    rows = [f for f in d.owner.get(s.base + "/api/files").json()["files"] if d.stem in f["name"] and f["id"] != d.fid]
    copy = d.owner.get(f"{s.base}/api/files/{rows[0]['id']}").body() if rows else b""
    d.res["the first tab's words are in the copy"] = bool(copy) and on(copy, "Words of the first tab") is not None


def his_comment_waits(d):
    """Her mouse button is down on the page, so the newer file can't come in; her words are refused."""
    pg, held, got = d.ada.pg, [], []
    d.caret_after_memory()
    pg.route(f"**/api/files/{d.fid}", lambda r: held.append(r) if r.request.method == "PUT" else r.continue_())
    d.ada.type(" ADAONE")
    d.s.need(d.comes(lambda: held), "her save is on its way")
    d.bob_says("Meanwhile")
    d.ada.front()
    pg.on("response", lambda r: got.append((r.request.method, r.status)) if f"/api/files/{d.fid}" in r.url else None)
    r = (d.ada.shell().get("pageRects") or [[200, 150, 800, 400]])[0]
    pg.mouse.move(r[0] + r[2] / 2, r[1] + 500)
    pg.mouse.down()
    pg.unroute(f"**/api/files/{d.fid}")
    held.pop(0).continue_()
    d.s.need(d.comes(lambda: ("PUT", 409) in got and ("GET", 200) in got, 20), "refused, and the newer file is here", got)
    pg.wait_for_timeout(1500)
    d.s.need("ADAONE" not in d.text() and not any("conflicted" in n for n in d.files()), "control: it waits")
    return pg


def older(d):
    older_version(d)
    his_comment_waits(d)
    look_at_oldest(d)
    d.ada.pg.mouse.up()
    d.ada.pg.wait_for_timeout(2500)
    d.s.click_text("history:close")
    d.s.need(d.comes(lambda: d.ada.shell().get("page") == "live"), "back to the file")
    d.wanted("memory ADAONE in", {"Meanwhile": "Sleep"})


def restore(d):
    older_version(d)
    his_comment_waits(d)
    look_at_oldest(d)
    d.ada.pg.mouse.up()
    d.s.click_text("history:restore")
    d.res["her words are in a copy"] = d.comes(lambda: any("ADAONE" in t for t in all_words(d)))
    d.res["the restored file is on the page"] = d.comes(lambda: d.ada.shell().get("page") == "live")
    d.res["not in the restored file"] = "ADAONE" not in d.text()
    d.res["her page says Saved"] = d.comes(d.ada.saved)


def demoted(d):
    s = d.s
    # A document of bob's: she may write in it, until he takes that back.
    r = d.bob.ctx.request.post(f"{s.base}/api/files?folder=bob&name={d.stem}-his.docx", data=word_file())
    s.need(r.status == 201, "bob's document is made", (r.status, r.text()[:200]))
    d.fid = r.json()["id"]
    share = lambda role: d.bob.ctx.request.post(f"{s.base}/api/files/{d.fid}/sharing", data=json.dumps({"people": {"ada": role}}), headers=J)  # noqa: E731
    s.need(share("edit").status < 400, "ada may write in it")
    for p in (d.ada, d.bob):
        p.pg.close(run_before_unload=False)
    d.owner = d.bob.ctx.request
    d.bob, d.ada = Page(s, "bob", d.bob.ctx, d.fid), Page(s, "ada", d.ada.ctx, d.fid)
    pg = his_comment_waits(d)
    s.need(share("view").status < 400, "she may only view it now")
    d.res["her page is told"] = d.comes(lambda: d.ada.shell().get("mode") == "viewing", 30)
    pg.mouse.up()
    pg.wait_for_timeout(4000)
    d.res["the file is as he left it"] = "ADAONE" not in d.text() and on(d.bytes(), "Meanwhile") is not None
    d.res["her words are still in her browser"] = pg.evaluate(COPIES) == 1
    print("  ada reads:", d.ada.says(), "| files:", d.files(), flush=True)


# ---- card 683: bob's own words when ada's save is there first
MAYBE = "This document has changed, so what you wrote may not be saved. Copy it, load the page again and add only what is missing there."
HERE = " Your posted comments are also kept in this browser."
ONLY = " Not all of it could be kept in this browser, so copy it before you close this tab."


def bobs_copies(d):
    """The documents bob's browser keeps for him, as bytes."""
    texts = d.bob.pg.evaluate("Object.keys(localStorage).filter(k=>k.startsWith('starbase.unsent.docs')).map(k=>localStorage.getItem(k))")
    return [base64.b64decode(t.split("\n", 4)[4]) for t in texts]


def kept_for_bob(d, *said):
    return any(all(on(b, t) is not None for t in said) for b in bobs_copies(d))


def ada_first(d):
    """Her words are in the file; bob's page is of before that."""
    d.caret_after_memory()
    d.ada.type(" ADAONE")
    d.s.need(d.comes(lambda: "memory ADAONE in" in d.text()), "control: her words are saved")
    d.bob.front()


def bob_told(d, words):
    ok = d.comes(lambda: d.bob.says()["bar"] == words, 20)
    print("  bob reads:", d.bob.says(), flush=True)
    return ok


def same_page(d):
    """Bob's page was neither read again nor loaded again."""
    return d.bob.shell().get("page") == "live" and d.bob.pg.evaluate("window.samePage === true") and not d.reads


def watch_bob(d):
    d.reads = []
    d.bob.pg.on("response", lambda r: d.reads.append(r.url) if r.request.method == "GET" and r.url.split("?")[0].endswith(f"/api/files/{d.fid}") else None)


def hers_untouched(d, *said):
    return "memory ADAONE in" in d.text() and all(on(d.bytes(), t) is None for t in said) and len(d.files()) == 1


def hiswords(d):
    s, res = d.s, d.res
    ada_first(d)
    watch_bob(d)
    d.bob.comment("Which students")
    res["told"] = bob_told(d, MAYBE + HERE)
    res["kept in the browser"] = d.comes(lambda: kept_for_bob(d, "Which students"), 5)
    d.bob.comment("Second remark", 9)
    res["the second is kept with the first"] = d.comes(lambda: kept_for_bob(d, "Which students", "Second remark"), 20)
    res["one copy"] = len(bobs_copies(d)) == 1
    d.bob.pg.wait_for_timeout(4000)
    res["both on his page"] = len(s.snapshot("balloons") or []) >= 2 and same_page(d)
    res["never Saved"] = d.bob.shell().get("saved") != "saved"
    res["her file is untouched"] = hers_untouched(d, "Which students", "Second remark")
    s.shot("hiswords-refused")
    d.bob_reads_again()
    res["offered after loading again"] = d.comes(lambda: d.bob.shell().get("unsent"), 15)
    s.click_text("save:unsent-send")
    res["Send says so"] = bob_told(d, MAYBE + HERE)
    res["still kept after Send"] = kept_for_bob(d, "Which students", "Second remark") and len(bobs_copies(d)) == 1
    res["her file is untouched by Send"] = hers_untouched(d, "Which students", "Second remark")
    s.shot("hiswords-sent")
    # What he is told to do.
    card = s.snapshot("balloons")[0]["rect"]
    s.click_xy(card[0] + card[2] / 2, card[1] + card[3] / 2)
    card = s.snapshot("balloons")[0]["rect"]
    s.click_xy(card[0] + 60, card[1] + 62)
    d.bob.pg.keyboard.press("Control+a")
    d.bob.pg.keyboard.press("Control+c")
    d.bob.pg.wait_for_timeout(500)
    s.shot("hiswords-copying")
    d.bob_reads_again()
    s.need(d.comes(lambda: d.bob.shell().get("unsent"), 15), "offered again")
    s.click_text("save:unsent-discard")
    res["Discard ends it"] = d.comes(lambda: not bobs_copies(d), 5)
    k = d.bob.pg.keyboard
    d.bob.click_page()
    s.hook("caret.docStart")
    for _ in range(5):
        k.press("Shift+ArrowRight")
    k.press("Control+Alt+m")
    d.bob.pg.wait_for_timeout(900)
    k.press("Control+v")
    d.bob.pg.wait_for_timeout(500)
    d.bob.click_page(500)
    res["pasted, it is in the file"] = d.comes(lambda: on(d.bytes(), "Which students") is not None or on(d.bytes(), "Second remark") is not None)
    res["with her words"] = "memory ADAONE in" in d.text()


def starts_reply(d, text, cards=2):
    """Bob's Comments panel is open and `text` is in the reply box of his older comment, not posted. That is the last
    of `cards`: a comment just written is above it, with Cancel where a reply box would be."""
    s = d.s
    if not d.bob.shell().get("commentsPaneOpen"):
        s.click_text("bar:comments")
        s.need(s.wait_for(lambda: s.snapshot("paneCards"), 10, 0.3), "his panel shows the comment")
    s.pg.wait_for_timeout(800)
    s.need(len(s.snapshot("paneCards") or []) == cards, "his comments are in the panel")
    x, y, w, h = s.snapshot("paneCards")[-1]["rect"]
    s.click_xy(x + w / 2, y + h - 26)
    s.pg.keyboard.type(text, delay=30)
    s.pg.wait_for_timeout(400)
    s.shot("reply-started")
    s.need(len(s.snapshot("paneCards")) == cards and s.snapshot("paneCards")[-1]["rect"][3] > h + 10, "his reply is in the box (the card grew by its buttons)")


def posts_reply(d):
    """Types on in the box he is in, and posts it with the Reply button under it."""
    s = d.s
    s.pg.keyboard.type(" and more", delay=30)
    s.pg.wait_for_timeout(500)
    s.shot("reply-before-posting")
    x, y, w, h = s.snapshot("paneCards")[-1]["rect"]
    s.click_xy(x + w - 40, y + h - 26)


def hisreply(d):
    s, res = d.s, d.res
    d.bob_says("Is this right")
    d.bob_reads_again()
    held = []
    ada_first(d)
    watch_bob(d)
    d.bob.pg.route(f"**/api/files/{d.fid}", lambda r: held.append(r) if r.request.method == "PUT" else r.continue_())
    d.bob.comment("Another remark", 9)
    s.need(d.comes(lambda: held or s.pg.wait_for_timeout(50), 15), "his save is on its way")
    starts_reply(d, "half a reply")
    d.bob.pg.unroute(f"**/api/files/{d.fid}")
    held.pop(0).continue_()
    res["told"] = bob_told(d, MAYBE + HERE)
    res["the page stays"] = same_page(d)
    s.shot("hisreply-refused")
    posts_reply(d)
    res["the whole reply is kept"] = d.comes(lambda: kept_for_bob(d, "Another remark", "half a reply and more"), 20)
    res["her file is untouched"] = hers_untouched(d, "Another remark", "half a reply")


def hisnoroom(d):
    ada_first(d)
    watch_bob(d)
    print("  the store refuses with", d.bob.pg.evaluate(FILL), flush=True)
    d.bob.comment("Which students")
    d.res["told that it isn't kept"] = bob_told(d, MAYBE + ONLY)
    d.res["nothing is kept"] = not bobs_copies(d)
    d.res["on his page"] = len(d.s.snapshot("balloons") or []) >= 1 and same_page(d)
    d.res["her file is untouched"] = hers_untouched(d, "Which students")


def renumbered(d):
    s, res = d.s, d.res
    d.bob_says("Is this right")
    d.bob_reads_again()
    watch_bob(d)
    held = []
    d.bob.pg.route(f"**/api/files/{d.fid}", lambda r: held.append(r) if r.request.method == "PUT" else r.continue_())
    d.bob.comment("Another remark", 9)
    s.need(d.comes(lambda: held or s.pg.wait_for_timeout(50), 15), "his save is on its way")
    starts_reply(d, "half a reply")
    d.bob.pg.unroute(f"**/api/files/{d.fid}")
    r = held.pop(0)
    got = r.fetch()
    r.fulfill(response=got, body=json.dumps({**got.json(), "reopen": True}))
    s.need(d.comes(lambda: on(d.bytes(), "Another remark") is not None, 10), "control: that save was taken")
    s.pg.wait_for_timeout(5000)
    res["the page waits for his reply"] = same_page(d)
    posts_reply(d)
    res["the whole reply is in the file"] = d.comes(lambda: on(d.bytes(), "half a reply and more") is not None, 20)
    res["then it is read again"] = d.comes(lambda: d.reads, 20) and d.comes(lambda: d.bob.shell().get("page") == "live")
    res["each once"] = all(times(d.bytes(), t) == 1 for t in ("Is this right", "Another remark", "half a reply and more"))


def hislost(d):
    """The server stores his save and the answer never comes: the newer file is his own."""
    s, res, gone = d.s, d.res, []
    ada_first(d)
    d.bob_reads_again()  # his page has her words: nobody but he changes the file after this
    watch_bob(d)

    def swallow(route):
        if route.request.method != "PUT":
            route.continue_()
        elif gone:
            route.abort()
        else:
            gone.append(route.fetch().status)
            route.abort()

    d.bob.pg.route(f"**/api/files/{d.fid}", swallow)
    d.bob.comment("Which students")
    s.need(d.comes(lambda: gone == [200] and times(d.bytes(), "Which students") == 1), "his save is stored, its answer is lost", gone)
    s.pg.wait_for_timeout(2000)
    d.bob.pg.unroute(f"**/api/files/{d.fid}")
    res["told that it may be there"] = d.comes(lambda: d.bob.says()["bar"] == MAYBE + HERE, 60)
    print("  bob reads:", d.bob.says(), flush=True)
    res["the page stays"] = same_page(d)
    s.shot("hislost-told")
    d.bob_reads_again()
    res["there after loading again"] = d.comes(lambda: len(s.snapshot("balloons") or []) == 1, 15)
    s.need(d.comes(lambda: d.bob.shell().get("unsent"), 15), "the kept copy is offered")
    s.click_text("save:unsent-send")
    res["Send says the same"] = bob_told(d, MAYBE + HERE)
    res["once in the file"] = times(d.bytes(), "Which students") == 1 and "memory ADAONE in" in d.text()


def hislater(d):
    """After a refusal the bar says his comments are kept: also one that is answered "signed out"
    (a 503 counts as offline, and those were always kept)."""
    ada_first(d)
    watch_bob(d)
    d.bob.comment("Which students")
    d.s.need(d.comes(lambda: kept_for_bob(d, "Which students"), 20), "the refused one is kept")
    out = []

    def answer(route):
        if route.request.method != "PUT":
            return route.continue_()
        out.append(1)
        return route.fulfill(status=401, body='{"error":"not signed in"}', headers=J)

    d.bob.pg.route(f"**/api/files/{d.fid}", answer)
    d.bob.comment("Second remark", 9)
    d.s.need(d.comes(lambda: out, 15), "the second was answered 401")
    d.res["the second is kept too"] = d.comes(lambda: kept_for_bob(d, "Which students", "Second remark"), 5)
    d.res["the page stays"] = same_page(d)


def hissend(d):
    """Send on a kept copy while a reply is half typed: the page isn't taken from under it."""
    s, res = d.s, d.res
    d.bob_says("Is this right")
    d.bob_reads_again()
    ada_first(d)
    d.bob.comment("Which students", 9)
    s.need(d.comes(lambda: kept_for_bob(d, "Which students"), 20), "the refused one is kept")
    d.bob_reads_again()
    s.need(d.comes(lambda: d.bob.shell().get("unsent"), 15), "offered")
    starts_reply(d, "half a reply", 1)
    s.click_text("save:unsent-send")
    res["told to finish it"] = d.comes(lambda: "Not sent: you are still writing a reply to a comment." in json.dumps(d.bob.says()), 5)
    print("  bob reads:", d.bob.says(), flush=True)
    s.shot("hissend-waits")
    res["still offered"] = bool(d.bob.shell().get("unsent"))
    x, y, w, h = s.snapshot("paneCards")[-1]["rect"]
    s.click_xy(x + w / 2, y + h - 62)
    posts_reply(d)
    res["the whole reply is in the file"] = d.comes(lambda: on(d.bytes(), "half a reply and more") is not None, 20)
    s.click_text("save:unsent-send")
    res["then Send tries"] = bob_told(d, MAYBE + HERE)
    res["the copy is still kept"] = kept_for_bob(d, "Which students")


def over_http(base):
    """The test server by the machine's own address: plain http as in the house, which `localhost` is not."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as k:
        k.connect(("10.255.255.255", 1))  # sends nothing
        return f"http://{k.getsockname()[0]}:{base.rsplit(':', 1)[1]}"


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.base = over_http(os.environ["SBK_BASE"])
                    s.sign_in("bob", PASSWORDS["bob"])
                    d = Two(s, case)
                res = d.res
                globals()[case](d)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {[k for k, v in res.items() if not v] or 'all'}", flush=True)
        fails += not ok
        time.sleep(1)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
