#!/usr/bin/env python3
"""Card 546, real input over plain http, with a browser store that is really full: Docs' offline bar says what is
kept in this browser and nothing more, and no tab takes another one's copy. "Claims" below = the bar says that all
changes are kept.
  big      : a document with a 5 MB picture, offline, typing. WANTED: no claim, nothing in the store.
  full     : a small one, offline: claim. The store is filled to the brim, more is typed. WANTED: "up to <time>",
             the older copy is still there; opened again it is offered with that time, and Send saves it.
  closing  : offline, kept, then more typed and the tab closed at once. WANTED: what the bar claimed last is in the
             store when the document is opened again.
  tabs     : tab A keeps words offline and is closed; tab B, open all along, saves. WANTED: A's words are offered; sent,
             they are in a copy beside the file, and nobody else is blamed.
  question : an earlier copy waits for its answer and the page goes offline. WANTED: the bar says offline; back
             online the question is asked again; Discard takes the earlier copy only.
  hang     : offline, then a server that takes the save and never answers. WANTED: what is typed then is kept too.
  waited   : a save hangs, the next one waits; the first fails and the next hangs too. WANTED: the next is kept.
  restored : offline, back, and an older version is restored before the next try. WANTED: her words are in a copy
             beside the file, and the bar goes though nothing else was saved.
  aside    : the same, but that copy can't be made; she types on, and that is saved. WANTED: her words stay in the
             browser until the copy is made.
  sentelsewhere : tab B asks about tab A's copy; A comes back and sends it. WANTED: the question goes.
  oldcopy  : a copy as versions before this one kept it. WANTED: offered, still there after a save, gone with Discard.
  dotted   : `NAME` opens a file `NAME.b` has a copy of. WANTED: nothing offered.
  noinfo   : `api/info` never answers. WANTED: kept all the same, and offered next time.
  pictures, picturesdark (only when asked for): every bar, 1200 and 1920 wide.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import base64, io, json, os, re, secrets, socket, struct, sys, time, traceback, zipfile, zlib

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, SetupError  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CASES = ["big", "full", "closing", "tabs", "question", "hang", "waited", "restored", "aside", "sentelsewhere", "oldcopy", "dotted", "noinfo"]  # pictures: only when asked for
J = {"content-type": "application/json"}
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
FILL = """(()=>{let n=0,s=1048576,why='';while(s>=1){try{localStorage.setItem('zz'+n+'_'+s,'x'.repeat(s));n++}catch(e){why=e.name;s=s>>1}}return why})()"""
EMPTY = "Object.keys(localStorage).filter(k=>k.startsWith('zz')).forEach(k=>localStorage.removeItem(k))"
COPIES = "Object.keys(localStorage).filter(k=>k.startsWith('starbase.unsent.')).map(k=>[k,localStorage.getItem(k)])"


def picture(n):
    raw = b"".join(b"\0" + os.urandom(n * 3) for _ in range(n))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))  # noqa: E731
    head = struct.pack(">IIBBBBB", n, n, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(raw, 1)) + chunk(b"IEND", b"")


def word_file(size=0, text="start"):
    """A small document; with `size`, a picture of size x size random points in it."""
    draw = f'xmlns:r="{R}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"'
    pic = '<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1800000" cy="1800000"/><wp:docPr id="1" name="p"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1800000" cy="1800000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>' if size else ""
    rel = f'<Relationship Id="rId1" Type="{R}/image" Target="media/p.png"/>' if size else ""
    rels = lambda x: f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{x}</Relationships>'  # noqa: E731
    parts = {
        "[Content_Types].xml": '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
        "_rels/.rels": rels(f'<Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/>'),
        "word/_rels/document.xml.rels": rels(rel),
        "word/document.xml": f"<w:document {W} {draw}><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p>{pic}</w:body></w:document>",
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as z:
        for name, xml in parts.items():
            z.writestr(name, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + xml)
        if size:
            z.writestr("word/media/p.png", picture(size))
    return out.getvalue()


def body(b):
    return "".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", zipfile.ZipFile(io.BytesIO(b)).read("word/document.xml").decode()))


def claims(bar):
    """The bar says that all changes are kept (the second: the versions before card 546)."""
    return "Your changes are kept" in (bar or "") or "kept here" in (bar or "")


class Doc:
    """A person of this run, their document, and the tabs they have it open in."""

    def __init__(self, s, case, size=0, user=None):
        self.s, self.res = s, {}
        ada = s.pw.request.new_context()
        r = ada.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
        s.need(r.status == 200, "ada signed in", r.status)
        self.user, self.password = user or "s546" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
        r = ada.post(s.base + "/api/users", data=json.dumps({"username": self.user, "name": "Eve", "password": self.password}), headers=J)
        s.need(r.status in (200, 201), "person made", (r.status, r.text()[:200]))
        self.api = s.pw.request.new_context()
        self.api.post(s.base + "/api/login", data=json.dumps({"username": self.user, "password": self.password}), headers=J)
        r = self.api.post(f"{s.base}/api/files?folder=&name=s546-{case}-{secrets.token_hex(3)}.docx", data=word_file(size))
        s.need(r.status in (200, 201), "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        s.sign_in(self.user, self.password)
        s.need(s.pg.evaluate("window.isSecureContext") is False, "plain http")

    def open(self, before=None):
        """The document in a new tab (a page that was there stays open)."""
        s = self.s
        s.pg = pg = s.ctx.new_page()
        pg.bring_to_front()  # a tab behind another one draws nothing in Chromium
        pg.on("dialog", lambda d: d.accept())
        if before:
            before(pg)
        s.open("docs", path=f"/docs/?file={self.fid}&test")
        s.need(s.wait_for(lambda: self.shell().get("page") == "live" and self.shell().get("title"), 60), "opened")
        pg.wait_for_timeout(2500)
        return pg

    def on(self, pg):
        self.s.pg = pg
        pg.bring_to_front()

    def close(self, pg):
        """As a person does: the browser asks, and they say yes."""
        pg.close(run_before_unload=True)
        end = time.time() + 15
        while not pg.is_closed() and time.time() < end:
            self.s.ctx.pages[0].wait_for_timeout(200)
        self.s.need(pg.is_closed(), "the tab is closed")

    def shell(self):
        return self.s.snapshot("shell") or {}

    def bar(self):
        return self.shell().get("offlineBar") or ""

    def asks(self):
        return self.shell().get("unsent") or ""

    def type(self, words):
        s = self.s
        r = (s.snapshot("pageRects") or [[200, 150, 800, 400]])[0]
        s.click_xy(r[0] + r[2] / 2, r[1] + 105)
        s.pg.keyboard.press("Control+Home")
        s.pg.keyboard.type(words + " ", delay=25)

    def copies(self):
        """Every copy in the store: (key, when it was typed, the document's words)."""
        out = []
        for key, text in self.s.pg.evaluate(COPIES):
            _, at, _, _, b64 = text.split("\n", 4)
            out.append((key, float(at), body(base64.b64decode(b64))))
        return out

    def kept(self, word):
        return any(word in c[2] for c in self.copies())

    def versions(self):
        got = self.api.get(f"{self.s.base}/api/files/{self.fid}/versions").json()
        return got["versions"] if isinstance(got, dict) else got

    def server(self):
        return body(self.api.get(f"{self.s.base}/api/files/{self.fid}").body())

    def goes_offline(self, words):
        """Types, and waits until the page says it can't reach the server."""
        self.type(words)
        self.s.need(self.s.wait_for(lambda: self.shell().get("saved") == "offline", 60), "offline")


def cut(pg):
    """This tab alone can't reach the server."""
    pg.route("**/api/**", lambda r: r.abort())


def uncut(pg):
    pg.unroute("**/api/**")


def word():
    return "w" + secrets.token_hex(4)


def big(s, d, res):
    with s.setup():
        d.open()
        a = word()
        s.ctx.set_offline(True)
        d.goes_offline(a)
        s.pg.wait_for_timeout(3000)
        s.need(a in (s.snapshot("text") or ""), "typed")
    bar = d.bar()
    print("  bar:", bar, "| copies:", len(d.copies()), flush=True)
    res["nothing is kept"] = not d.copies()
    res["and the bar says so"] = bar == "Offline. Your changes are only in this tab. Keep it open until they're sent."
    s.ctx.set_offline(False)
    res["sent by itself"] = s.wait_for(lambda: a in d.server() and not d.bar(), 60)


def full(s, d, res):
    a, b = word(), word()
    with s.setup():
        pg = d.open()
        s.ctx.set_offline(True)
        d.goes_offline(a)
        s.need(s.wait_for(lambda: d.kept(a), 20), "kept")
    res["kept, and says so"] = s.wait_for(lambda: d.bar() == "Offline. Your changes are kept in this browser. Keep this tab open to send them.", 10)
    with s.setup():
        why = pg.evaluate(FILL)
        s.need("uota" in why, "the store is really full", why)
        d.type(b + " " + " ".join(secrets.token_hex(8) for _ in range(40)))
        pg.wait_for_timeout(6000)
        s.need(not d.kept(b) and d.kept(a), "the newer words were refused", why)
    bar = d.bar()
    at = pg.evaluate("t=>{const d=new Date(t*1000);return String(d.getHours()).padStart(2,'0')+':'+String(d.getMinutes()).padStart(2,'0')}", d.copies()[0][1])
    print("  bar:", bar, "| refused with", why, flush=True)
    res["the bar says up to when"] = bar == f"Offline. Changes up to {at} are kept in this browser, newer ones only in this tab. Keep it open."
    rest = s.ctx.new_page()
    d.close(pg)
    s.ctx.set_offline(False)
    rest.goto(s.base + "/")
    rest.evaluate(EMPTY)
    d.open()
    print("  asks:", d.asks(), flush=True)
    res["asked with that time"] = d.asks() == f"Unsent changes found, up to today {at}."
    s.click_text("save:unsent-send")
    res["sent"] = s.wait_for(lambda: a in d.server() and d.shell().get("saved") == "saved", 60)
    res["gone from the browser"] = not d.copies()


def closing(s, d, res):
    a, b = word(), word()
    with s.setup():
        pg = d.open()
        s.ctx.set_offline(True)
        d.goes_offline(a)
        s.need(s.wait_for(lambda: claims(d.bar()), 20), "kept")
    pg.keyboard.type(b + " ", delay=10)
    bar = d.bar()
    s.ctx.new_page()
    d.close(pg)
    s.ctx.set_offline(False)
    d.open()
    there = d.kept(b)
    print("  just typed, bar:", bar, "| those words are kept:", there, "| asks:", d.asks(), flush=True)
    res["no claim it didn't keep"] = bool(bar) and (there or not claims(bar))
    res["the words before are there"] = d.kept(a) and bool(d.asks())


def tabs(s, d, res):
    a, b = word(), word()
    with s.setup():
        tab_b, tab_a = d.open(), d.open()
        cut(tab_a)
        d.goes_offline(a)
        s.need(d.kept(a), "kept")
        d.close(tab_a)
        d.on(tab_b)
        d.type(b)
        s.need(s.wait_for(lambda: b in d.server(), 60), "the other tab saved")
        tab_b.wait_for_timeout(1500)
    res["still kept"] = d.kept(a)
    d.open()
    res["offered"] = bool(d.asks())
    if d.asks():
        s.click_text("save:unsent-send")
        res["sent"] = s.wait_for(lambda: a in (s.snapshot("text") or "") and d.shell().get("saved") == "saved" and not d.copies(), 60)
        res["the other tab's words stand"] = b in d.server() and a not in d.server()
        said = d.shell().get("notice") or ""
        print("  said:", said, flush=True)
        res["said"] = said.startswith("The document has changed since, so these changes are in ") and "(conflicted copy)" in said


def question(s, d, res):
    a, b = word(), word()
    with s.setup():
        pg = d.open()
        cut(pg)
        d.goes_offline(a)
        d.close(pg)
        pg = d.open()
        s.need(d.asks(), "asked")
        cut(pg)
        d.goes_offline(b)
        pg.wait_for_timeout(1500)
    print("  bar:", d.bar(), "| asks:", d.asks(), "| target:", [t for t in (s.snapshot("targets") or {}) if t.startswith("save:")], flush=True)
    shown = s.snapshot("targets") or {}
    res["the bar says offline"] = "save:offline-bar" in shown and "save:unsent" not in shown
    res["both are kept"] = d.kept(a) and d.kept(b)
    uncut(pg)
    res["asked again"] = s.wait_for(lambda: d.asks() and b in d.server(), 60)
    res["the earlier one is still kept"] = d.kept(a)
    s.click_text("save:unsent-discard")
    res["Discard"] = s.wait_for(lambda: not d.asks() and not d.copies(), 10)


def hang(s, d, res):
    a, b = word(), word()
    with s.setup():
        pg = d.open()
        cut(pg)
        d.goes_offline(a)
        uncut(pg)
        held = []
        pg.route("**/api/files/*", lambda r: held.append(r) if r.request.method == "PUT" else r.continue_())
        s.need(s.wait_for(lambda: held, 60), "the next try hangs")
    bar = d.bar()
    pg.keyboard.type(b + " ", delay=10)
    res["the bar stays meanwhile"] = bool(bar)
    res["the newest words are kept"] = s.wait_for(lambda: d.kept(b), 15)
    res["no answer came"] = len(held) == 1
    res["the bar stays"] = bool(d.bar())
    for r in held:
        r.abort()


def waited(s, d, res):
    a, b, held = word(), word(), []
    with s.setup():
        pg = d.open()
        pg.route("**/api/files/*", lambda r: held.append(r) if r.request.method == "PUT" else r.continue_())
        d.type(a)
        s.need(s.wait_for(lambda: held, 30), "the first save hangs")
        pg.keyboard.type(b + " ", delay=10)
        pg.wait_for_timeout(4000)
        held[0].abort()
        s.need(s.wait_for(lambda: len(held) == 2, 10, 0.2), "the next one hangs too")
    res["the one that waited is kept"] = s.wait_for(lambda: d.kept(b), 8)
    res["no answer came"] = len(held) == 2
    held[1].abort()


def restore_before_the_next_try(s, d, a):
    """Offline with `a`, four tries; the next is 16 s away when the server is back and she restores."""
    tries = []

    def refuse(r):
        if r.request.method != "PUT":
            return r.continue_()
        tries.append(1)
        r.abort()

    pg = d.open()
    d.type(word())
    s.need(s.wait_for(lambda: d.shell().get("saved") == "saved" and len(d.versions()) > 0, 60), "an older version")
    pg.route("**/api/files/*", refuse)
    d.goes_offline(a)
    s.need(s.wait_for(lambda: len(tries) >= 4, 60, 0.2) and d.kept(a), "four tries, kept")
    pg.unroute("**/api/files/*")
    s.click_text("save-icon")
    rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
    s.need(s.wait_for(rows, 10, 0.2), "older versions in the panel")
    s.click_text(rows()[-1])
    s.need(s.wait_for(lambda: d.shell().get("page") == "older", 10, 0.2), "the older version is shown")
    s.need(a not in d.server(), "not sent yet")
    return pg


def restored(s, d, res):
    a = word()
    with s.setup():
        restore_before_the_next_try(s, d, a)
    s.click_text("history:restore")
    res["a copy beside the file"] = s.wait_for(lambda: "(conflicted copy)" in (d.shell().get("notice") or ""), 30)
    res["the bar goes"] = s.wait_for(lambda: d.shell().get("page") == "live" and not d.bar(), 10)
    res["nothing left in the browser"] = not d.copies()


def aside(s, d, res):
    a, b = word(), word()
    with s.setup():
        pg = restore_before_the_next_try(s, d, a)
        pg.route("**/api/files?*", lambda r: r.abort() if r.request.method == "POST" else r.continue_())
        s.click_text("history:restore")
        s.need(s.wait_for(lambda: d.shell().get("page") == "live" and a not in (s.snapshot("text") or ""), 30), "restored")
        d.type(b)
        s.need(s.wait_for(lambda: b in d.server(), 60), "typed on, and saved")
        pg.wait_for_timeout(1500)
    res["the words stay kept"] = d.kept(a)
    pg.unroute("**/api/files?*")
    res["the copy is made"] = s.wait_for(lambda: "(conflicted copy)" in (d.shell().get("notice") or ""), 60)
    res["then it goes"] = s.wait_for(lambda: not d.copies(), 10)


def sentelsewhere(s, d, res):
    a = word()
    with s.setup():
        tab_a = d.open()
        cut(tab_a)
        d.goes_offline(a)
        s.need(d.kept(a), "kept")
        tab_b = d.open()
        s.need(d.asks(), "asked in the other tab")
        d.on(tab_a)
        uncut(tab_a)
        s.need(s.wait_for(lambda: a in d.server(), 60), "sent by its own tab")
        d.on(tab_b)
    res["the question goes"] = s.wait_for(lambda: not d.asks(), 10)


def plant(d, user, words):
    """The copy a version before this one kept for `user`, of this document."""
    d.s.pg.goto(d.s.base + "/")
    text = "\n".join(["v1", str(time.time() - 3600), '"none"', "Plan.docx", base64.b64encode(word_file(text=words)).decode()])
    key = f"starbase.unsent.docs.{user}.{d.fid}"
    d.s.pg.evaluate("([k,t])=>localStorage.setItem(k,t)", [key, text])
    return key


def oldcopy(s, d, res):
    a = word()
    with s.setup():
        plant(d, d.user, "oldwords")
        d.open()
    res["offered"] = bool(d.asks())
    d.type(a)
    s.wait_for(lambda: a in d.server(), 60)
    s.pg.wait_for_timeout(1500)
    res["still there after a save"] = d.kept("oldwords") and bool(d.asks())
    s.click_text("save:unsent-discard")
    res["gone with Discard"] = s.wait_for(lambda: not d.asks() and not d.copies(), 10)
    d.open()
    res["not offered again"] = not d.asks()


def dotted(s, d, res):
    a = word()
    with s.setup():
        # Kept by this version, then put where a version before card 647 kept `NAME.b`'s copy of this very file.
        pg = d.open()
        cut(pg)
        d.goes_offline(a)
        keys = [c[0] for c in d.copies()]
        s.need(len(keys) == 1 and "//account/" in keys[0], "one copy", keys)
        d.close(pg)
        s.pg = s.ctx.new_page()
        plant(d, d.user + ".b", "oldwords")
        s.pg.evaluate("([k,n])=>{localStorage.setItem(n,localStorage.getItem(k));localStorage.removeItem(k)}", [keys[0], f"starbase.unsent.docs/{d.user}.b/{d.fid}/earlier"])
        d.open()
    res["nothing offered"] = not d.asks()
    res["nothing taken"] = len(d.copies()) == 2


def noinfo(s, d, res):
    a = word()
    with s.setup():
        pg = d.open(lambda p: p.route("**/api/info*", lambda r: r.abort()))
        cut(pg)
        d.goes_offline(a)
        pg.wait_for_timeout(1500)
    print("  bar:", d.bar(), flush=True)
    res["kept, and says so"] = d.kept(a) and claims(d.bar())
    d.close(pg)
    d.open(lambda p: p.route("**/api/info*", lambda r: r.abort()))
    res["offered"] = bool(d.asks())


def pictures(s, d, res):
    """Look at them: nothing here says that they are right."""
    a = word()
    pg = d.open()
    theme = s.theme

    def shots(name):
        for w in (1200, 1920):
            pg.set_viewport_size({"width": w, "height": 800})
            pg.wait_for_timeout(1500)
            s.shot(f"{name}-{theme}-{w}")
            words = d.bar() or d.asks()
            print(f"  {name} {theme} {w}:", words, flush=True)
            res[f"{name} {w}"] = bool(words)

    s.ctx.set_offline(True)
    d.goes_offline(a)
    s.wait_for(lambda: d.bar().startswith("Offline. Your changes are kept"), 10)
    shots("kept")
    pg.evaluate(FILL)
    d.type(" ".join(secrets.token_hex(8) for _ in range(60)))
    pg.wait_for_timeout(5000)
    shots("older")
    # Another tab threw the copy away, and there is no room for a new one.
    other = s.ctx.new_page()
    s.ctx.set_offline(False)
    cut(pg)
    other.goto(s.base + "/")
    left = other.evaluate(COPIES)
    other.evaluate("k=>localStorage.removeItem(k)", left[0][0])
    other.evaluate(FILL)
    d.on(pg)
    pg.wait_for_timeout(2000)
    shots("notkept")
    other.evaluate(EMPTY)
    other.evaluate("([k,t])=>localStorage.setItem(k,t)", left[0])
    d.close(pg)
    pg = d.open()
    shots("question")


picturesdark = pictures


def over_http(base):
    """The test server by the machine's own address: plain http as in the house, which `localhost` is not."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as k:
        k.connect(("10.255.255.255", 1))  # sends nothing
        return f"http://{k.getsockname()[0]}:{base.rsplit(':', 1)[1]}"


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos and pos[0] in ("chromium", "firefox") else os.environ.get("SBK_BROWSER", "chromium")
    asked = [x for x in pos if x not in ("chromium", "firefox")]
    fails = blind = 0
    for case in asked[0].split(",") if asked else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark" if case == "picturesdark" else "light") as s:
                with s.setup():
                    s.base = over_http(os.environ["SBK_BASE"])
                    d = Doc(s, case, size=1300 if case == "big" else 0)
                globals()[case](s, d, res)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        except SetupError as e:
            blind += 1
            print(f"INVALID: [{br}] {case}: {str(e)[:300]}", flush=True)
            Session._open = False
            continue
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
        time.sleep(1)
    sys.exit(1 if fails else 3 if blind else 0)


if __name__ == "__main__":
    main()
