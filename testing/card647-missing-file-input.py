#!/usr/bin/env python3
"""Card 647, real input: an address that names something that can't be opened says so, and gives nothing to type into.
  APP:gone   (sheets, docs, slides) the file was deleted. WANTED: the page "This ... isn't open"; "Try again" says the same;
             typing and Ctrl+S send nothing and make no file; "Open Drive" leads to Drive.
  APP:new    the same, and "New ..." asks for a new file.
  APP:hidden bob opens a file of ada's he may not see, and one that never was. WANTED: the same page to the pixel.
  APP:away   the server can't be reached for the first reads. WANTED: "Try again" (Docs: by itself); then the file opens.
  APP:passing the first read is answered "not there" (storage away for a moment). WANTED: "Try again" opens it.
  APP:other  (sheets, slides) the read is answered to bob, who signed in meanwhile. WANTED: not called gone; once ada is
             back, "Try again" opens it.
  APP:damaged the file is cut in half. WANTED: the page; the file on the server is untouched.
  APP:vanish the file is deleted while it is open. WANTED: what is on the page stays (as before card 647).
  APP:whole  control: a file that is there opens without the page, and what is typed is saved.
  docs:kept  words this browser kept (saves failed), then the file is deleted. WANTED: they can be downloaded, and stay.
  docs:account  a kept copy belongs to the account that typed it: two accounts, one after the other. WANTED: on the
             page only its own. A copy of an earlier version, which names no account, is offered once the document is open.
  sheets:typed  typed while the file is still on its way, which then turns out gone. WANTED: nothing sent.
  sheets:draft  a kept draft belongs to the person who typed it: two people, one tab.
  kanban:gone, notes:gone   WANTED: said, no other app or notebook in its place; the button leads on.
  kanban:away, notes:away   the list can't be read. WANTED: not called gone; it opens once the server answers.
  kanban:later  Back or Forward to a board made after the page read its list. WANTED: it opens; one that is gone: said.
  notes:back  Back to a notebook deleted meanwhile. WANTED: said.
  pictures   every page, light and dark (only when asked for).
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [app:case,...]."""
import base64, io, json, os, re, secrets, sys, time, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
EDITORS = {"sheets": ("/", "sheet", "xlsx"), "docs": ("/docs/", "doc", "docx"), "slides": ("/slides/", "slides", "pptx")}
CASES = [f"{a}:{c}" for a in EDITORS for c in ("whole", "gone", "new", "hidden", "away", "passing", "damaged", "vanish")]
CASES += ["docs:kept", "docs:account", "sheets:typed", "sheets:draft", "sheets:other", "slides:other", "kanban:gone", "kanban:away", "kanban:later", "notes:gone", "notes:away", "notes:back"]
PAGE, AGAIN, HOME, NEW, KEPT = "page:not-open", "page:not-open:again", "page:not-open:home", "page:not-open:new", "page:not-open:kept:0"
J = {"content-type": "application/json"}
# The most that any colour of any point differs (0-255): the browser's own drawing gives 1 now and then.
APART = """async two => { const px = await Promise.all(two.map(async b => { const i = new Image(); i.src = 'data:image/png;base64,' + b; await i.decode();
  const c = new OffscreenCanvas(i.width, i.height).getContext('2d'); c.drawImage(i, 0, 0); return c.getImageData(0, 0, i.width, i.height).data; }));
  if (px[0].length !== px[1].length || !px[0].some(v => v < 100)) return 999;
  return px[0].reduce((m, v, i) => Math.max(m, Math.abs(v - px[1][i])), 0); }"""
COPIES = "Object.keys(localStorage).filter(k=>k.startsWith('starbase.unsent.')).length"


class Run:
    def __init__(self, s, app, case):
        self.s, self.app, self.case, self.res, self.sent = s, app, case, {}, []
        self.stem = f"c647-{app}-{case}-{secrets.token_hex(3)}"
        self.rq = s.ctx.request
        s.pg.on("request", lambda r: self.sent.append(f"{r.method} {r.url}") if r.method in ("PUT", "POST") and re.search(r"/api/(files|new|live)", r.url) else None)
        s.pg.on("dialog", lambda d: d.accept())

    def js(self, r, what):
        self.s.need(r.status < 300, what, (r.status, r.text()[:200]))
        return r.json()

    def make(self):
        path, kind, self.ext = EDITORS[self.app]
        return self.js(self.rq.post(f"{self.s.base}/api/new?kind={kind}&name={self.stem}&folder=&token={self.stem}"), "file made")["id"]

    def delete(self, fid):
        at = f"{self.s.base}/api/{'notes' if self.app == 'notes' else 'files'}/{fid}"
        r = self.rq.delete(at)
        self.s.need(r.status < 300, "deleted", (r.status, r.text()[:200]))
        self.s.need(self.rq.get(at).status in (403, 404), "gone")

    def go(self, fid):
        self.s.open(self.app, path=f"{EDITORS[self.app][0]}?file={fid}&test")

    def names(self):
        r = self.rq.get(self.s.base + "/api/files")
        assert r.status == 200, f"the list: {r.status}"
        return sorted(f["name"] for f in r.json()["files"] if "Untitled" in f["name"] or self.stem in f["name"])

    def targets(self):
        return self.s.snapshot("targets") or {}

    def has(self, name, secs=15):
        return bool(self.s.wait_for(lambda: name in self.targets(), secs))

    def lacks(self, name):
        """Not there, on a page that does tell its targets."""
        self.s.pg.wait_for_timeout(1500)
        return name not in self.targets()

    def press(self, name):
        assert self.has(name, 5), f"no button {name}"
        self.s.click_xy(*self.targets()[name][:2], name=name)

    def type(self, text):
        """In Slides a new slide: there is nothing to type into on an empty one."""
        s = self.s
        if self.app == "slides":
            try:
                s.hook("slide.new")
            except Exception as e:
                print("  slide.new:", str(e)[:120], flush=True)
            return
        s.click_xy(640, 420, settle=0.3)
        s.pg.keyboard.type(text, delay=25)
        if self.app == "sheets":
            s.pg.keyboard.press("Enter")

    def nothing_goes(self):
        """Typing and Ctrl+S: nothing is sent, no file is made."""
        before = self.names()
        n = len(self.sent)
        self.type("GONEWORDS")
        self.s.key("ctrl+s")
        self.s.pg.wait_for_timeout(8000)
        new = self.sent[n:]
        self.res["nothing is sent"] = not [x for x in new if not re.search(r"/live|/versions", x)]
        self.res["no file is made"] = self.names() == before
        if self.app == "docs":
            self.res["the typing is nowhere"] = "GONEWORDS" not in (self.s.snapshot("text") or "")
        if new:
            print("  sent:", new[:5], flush=True)

    def server(self, fid):
        """The words of the file on the server (Slides: how many slides)."""
        r = self.rq.get(f"{self.s.base}/api/files/{fid}")
        assert r.status == 200, f"reading it: {r.status}"
        z = zipfile.ZipFile(io.BytesIO(r.body()))
        if self.app == "slides":
            return len([n for n in z.namelist() if re.match(r"ppt/slides/slide\d+\.xml$", n)])
        return " ".join(re.sub(r"<[^>]+>", "", z.read(n).decode()) for n in z.namelist() if re.match(r"(word/document|xl/sharedStrings|xl/worksheets/sheet\d+)\.xml$", n))

    def opened(self, fid):
        """The file is on the page: what is typed gets into it."""
        n = self.server(fid)
        self.type("HERE")
        return bool(self.s.wait_for(lambda: self.server(fid) > n if self.app == "slides" else "HERE" in self.server(fid), 40, 1))


def whole(r):
    fid = r.make()
    r.go(fid)
    r.s.pg.wait_for_timeout(5000)
    r.res["no such page"] = r.lacks(PAGE)
    r.res["typing is sent"] = r.opened(fid)


def gone(r):
    fid = r.make()
    r.delete(fid)
    r.go(fid)
    r.res["it is said"] = r.has(PAGE)
    r.s.shot(f"{r.app}-gone")
    r.press(AGAIN)
    r.s.pg.wait_for_timeout(3000)
    r.res["Try again: the same is said"] = r.has(PAGE, 10) and r.has(AGAIN, 3)
    if r.app == "sheets":
        r.res["not called saved or unsaved"] = r.s.snapshot("saveIcon") == "viewonly"
    r.nothing_goes()
    r.res["still said"] = r.has(PAGE, 3)
    r.press(HOME)
    r.res["leads to Drive"] = bool(r.s.wait_for(lambda: "file=" not in r.s.pg.url and "/docs/" not in r.s.pg.url and "/slides/" not in r.s.pg.url, 20))


def new(r):
    fid = r.make()
    r.delete(fid)
    r.go(fid)
    r.res["it is said"] = r.has(NEW)
    before = set(r.targets())
    r.press(NEW)
    r.s.pg.wait_for_timeout(2500)
    r.s.shot(f"{r.app}-new")
    more = sorted(set(r.targets()) - before)
    print("  new targets:", more[:12], flush=True)
    r.res["it asks for a new one"] = bool(more)


def hidden(r):
    s = r.s
    fid = r.make()
    s.ctx.clear_cookies()
    s.sign_in("bob")
    shots, said = [], []
    for i in (fid, secrets.token_hex(len(fid) // 2)):
        a = r.rq.get(f"{s.base}/api/files/{i}")
        said.append((a.status, a.text()))
        r.go(i)
        r.res[f"it is said ({len(shots)})"] = r.has(PAGE)
        s.pg.mouse.move(5, 790)
        s.pg.wait_for_timeout(2500)
        t = r.targets()[PAGE]
        shots.append((t, s.pg.screenshot(clip={"x": 200, "y": 122, "width": 880, "height": 560})))
    print("  the server:", said, flush=True)
    if shots[0] != shots[1]:
        print("  places:", shots[0][0], shots[1][0], flush=True)
        for i, (_, png) in enumerate(shots):
            with open(f"shots/{r.app}-hidden-{i}.png", "wb") as f:
                f.write(png)
    r.res["the server says the same"] = said[0] == said[1]
    r.res["the page is the same"] = shots[0][0] == shots[1][0] and s.pg.evaluate(APART, [base64.b64encode(x[1]).decode() for x in shots]) <= 2


def away(r):
    s, fid = r.s, r.make()
    cut = [True]
    s.pg.route(re.compile(rf"/api/files/{fid}(\?.*)?$"), lambda route: route.abort() if cut[0] and route.request.method == "GET" else route.continue_())
    r.go(fid)
    r.res["it is said"] = r.has(PAGE)
    s.shot(f"{r.app}-away")
    r.nothing_goes()
    if r.app == "docs":
        r.res["no button: it asks by itself"] = r.lacks(AGAIN)
        cut[0] = False
    else:
        r.res["Try again is there"] = r.has(AGAIN, 3)
        r.press(AGAIN)
        s.pg.wait_for_timeout(3000)
        r.res["still away, still said"] = r.has(PAGE, 5)
        cut[0] = False
        r.press(AGAIN)
    r.res["then it opens"] = bool(s.wait_for(lambda: PAGE not in r.targets(), 40))
    s.pg.wait_for_timeout(3000)
    r.res["and typing is sent"] = r.opened(fid)


def passing(r):
    s, fid = r.s, r.make()
    miss = r.rq.get(f"{s.base}/api/files/{secrets.token_hex(8)}")
    s.need(miss.status == 404, "the server's own words for a file that isn't there", miss.status)
    cut = [True]
    s.pg.route(re.compile(rf"/api/files/{fid}(\?.*)?$"), lambda route: route.fulfill(status=404, headers=miss.headers, body=miss.text()) if cut[0] and route.request.method == "GET" else route.continue_())
    r.go(fid)
    r.res["it is said"] = r.has(PAGE)
    cut[0] = False
    r.press(AGAIN)
    r.res["then it opens"] = bool(s.wait_for(lambda: PAGE not in r.targets(), 40))
    s.pg.wait_for_timeout(3000)
    r.res["and typing is sent"] = r.opened(fid)


def other(r):
    s, fid = r.s, r.make()
    cut, held = [True], []
    at = f"{s.base}/api/files/{fid}"
    s.pg.route(re.compile(rf"/api/files/{fid}(\?.*)?$"), lambda route: held.append(route) if cut[0] and route.request.method == "GET" else route.continue_())
    r.go(fid)
    s.need(s.wait_for(lambda: held, 20), "the read is held")
    s.pg.wait_for_timeout(2000)  # the page has heard whose it is
    s.ctx.clear_cookies()
    s.sign_in("bob")
    his = r.rq.get(at)
    s.need(his.status in (403, 404) and his.headers.get("x-starbase-person") == "bob", "bob is refused", (his.status, his.headers))
    for h in held:
        h.fulfill(status=his.status, headers=his.headers, body=his.text())
    r.res["it is said"] = r.has(PAGE)
    r.res["not as not there"] = r.lacks(NEW) and AGAIN in r.targets()
    s.shot(f"{r.app}-other")
    s.ctx.clear_cookies()
    s.sign_in("ada")
    cut[0] = False
    r.press(AGAIN)
    r.res["back, it opens"] = bool(s.wait_for(lambda: PAGE not in r.targets(), 40))
    s.pg.wait_for_timeout(3000)
    r.res["and typing is sent"] = r.opened(fid)


# The live connection, so that the server's "load again" (a newer Starbase) can be given to the page.
SOCKET = "(() => { const W = window.WebSocket; window.WebSocket = class extends W { constructor(...a) { super(...a); window.__c647 = this; } }; })()"
IN_TAB = "w => Object.values(sessionStorage).some(v => v.includes(w))"


def draft(r):
    s, fid = r.s, r.make()
    s.pg.add_init_script(SOCKET)

    def typing(words):
        """Into a cell, without Enter; then the page is told to load again."""
        s.click_xy(640, 420, settle=0.3)
        s.pg.keyboard.type(words, delay=25)
        s.pg.wait_for_timeout(500)

    def loads_again(who):
        s.ctx.clear_cookies()
        s.sign_in(who)
        s.pg.evaluate("() => { for (const k of Object.keys(sessionStorage)) if (k.startsWith('starsheets_reload_')) sessionStorage.removeItem(k); window.__c647old = 1; }")
        s.pg.evaluate("""() => window.__c647.dispatchEvent(new MessageEvent('message', { data: '{"t":"reload"}' }))""")
        s.need(s.wait_for(lambda: s.pg.evaluate("() => !window.__c647old && !!window.starsheets"), 60), "the page loaded again")
        s.pg.wait_for_timeout(6000)

    def enters(words):
        s.pg.mouse.move(640, 600)
        s.pg.keyboard.press("Enter")
        return bool(s.wait_for(lambda: words in r.server(fid), 40, 1))

    r.go(fid)
    s.pg.wait_for_timeout(5000)
    typing("ADASONE")
    loads_again("ada")
    r.res["ada: her cell is open again"] = enters("ADASONE")
    typing("ADASTWO")
    loads_again("bob")
    s.need(s.pg.evaluate(IN_TAB, "ADASTWO"), "ada's words are kept in this tab")
    r.res["bob, not shared: the page"] = r.has(PAGE)
    r.res["bob, not shared: nothing kept is shown"] = r.lacks(KEPT)
    s.shot("sheets-draft-bob")
    s.ctx.clear_cookies()
    s.sign_in("ada")
    r.js(r.rq.post(f"{s.base}/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": "edit"}}), headers=J), "shared")
    s.ctx.clear_cookies()
    s.sign_in("bob")
    r.go(fid)
    s.pg.wait_for_timeout(6000)
    s.need(r.lacks(PAGE), "bob has it open")
    s.pg.keyboard.press("Enter")
    s.pg.wait_for_timeout(1000)
    r.type("BOBSOWN")
    r.res["bob, shared: his own typing arrives"] = bool(s.wait_for(lambda: "BOBSOWN" in r.server(fid), 40, 1))
    r.res["bob, shared: no cell of ada's opened"] = "ADASTWO" not in r.server(fid)
    r.res["and hers are still kept"] = s.pg.evaluate(IN_TAB, "ADASTWO")
    s.ctx.clear_cookies()
    s.sign_in("ada")
    r.go(fid)
    s.pg.wait_for_timeout(6000)
    r.res["ada again: they are there"] = enters("ADASTWO")
    r.res["given back once"] = not s.pg.evaluate(IN_TAB, "ADASTWO")
    typing("ADASTHREE")
    gone = [True]
    miss = r.rq.get(f"{s.base}/api/files/{secrets.token_hex(8)}")
    s.pg.route(re.compile(rf"/api/files/{fid}(\?.*)?$"), lambda route: route.fulfill(status=404, headers=miss.headers, body=miss.text()) if gone[0] and route.request.method == "GET" else route.continue_())
    loads_again("ada")
    r.res["ada, not there: her words are on the page"] = r.has(PAGE) and r.has(KEPT, 10)
    s.shot("sheets-draft-ada")
    gone[0] = False
    r.press(AGAIN)
    s.pg.wait_for_timeout(6000)
    r.res["and in the cell when it opens"] = enters("ADASTHREE")


def damaged(r):
    s = r.s
    whole_file = r.rq.get(f"{s.base}/api/files/{r.make()}").body()
    data = whole_file[: len(whole_file) // 2]
    fid = r.js(r.rq.post(f"{s.base}/api/files?folder=&name={r.stem}-cut.{r.ext}&as_is=1", data=data), "uploaded")["id"]
    r.go(fid)
    r.res["it is said"] = r.has(PAGE, 20)
    s.shot(f"{r.app}-damaged")
    r.nothing_goes()
    r.res["the file is untouched"] = r.rq.get(f"{s.base}/api/files/{fid}").body() == data


def vanish(r):
    s, fid = r.s, r.make()
    r.go(fid)
    s.pg.wait_for_timeout(4000)
    s.need(r.opened(fid), "typing is sent")
    s.pg.wait_for_timeout(4000)
    r.delete(fid)
    r.type("AFTER")
    s.pg.wait_for_timeout(15000)
    s.shot(f"{r.app}-vanish")
    r.res["what is open stays in sight"] = r.lacks(PAGE)


def kept(r):
    s, fid = r.s, r.make()
    r.go(fid)
    s.pg.wait_for_timeout(4000)
    s.pg.route(re.compile(rf"/api/files/{fid}"), lambda route: route.abort() if route.request.method == "PUT" else route.continue_())
    r.type("KEPTWORDS")
    s.need(s.wait_for(lambda: s.pg.evaluate(COPIES) > 0, 60), "the browser keeps a copy")
    s.pg.wait_for_timeout(3000)
    r.delete(fid)
    s.pg.unroute_all()
    n = s.pg.evaluate(COPIES)
    r.go(fid)
    r.res["it is said"] = r.has(PAGE)
    r.res["the copy is offered"] = r.has(KEPT, 5)
    s.shot("docs-kept")
    with s.pg.expect_download(timeout=15000) as d:
        r.press(KEPT)
    z = zipfile.ZipFile(d.value.path())
    r.res["with the words"] = "KEPTWORDS" in re.sub(r"<[^>]+>", "", z.read("word/document.xml").decode())
    r.res["and it stays in the browser"] = s.pg.evaluate(COPIES) == n > 0


def account(r):
    s, fid = r.s, r.make()
    u, p = "nia" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
    asks = "save:unsent-discard"

    def as_(who, pw=None):
        s.ctx.clear_cookies()
        s.sign_in(who, pw)

    def as_ada(what):
        as_("ada")
        what()
        as_(u, p)

    new_account = lambda: r.js(r.rq.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=J), "an account")  # noqa: E731
    share = lambda how: r.js(r.rq.post(f"{s.base}/api/files/{fid}/sharing", data=json.dumps({"people": {u: how}}), headers=J), "sharing")  # noqa: E731
    refused = lambda: s.need(r.rq.get(f"{s.base}/api/files/{fid}").status in (403, 404), "the server refuses the file")  # noqa: E731

    as_ada(lambda: (new_account(), share("edit")))
    r.go(fid)
    s.pg.wait_for_timeout(4000)
    s.pg.route(re.compile(rf"/api/files/{fid}"), lambda route: route.abort() if route.request.method == "PUT" else route.continue_())
    r.type("NIASWORDS")
    s.need(s.wait_for(lambda: s.pg.evaluate(COPIES) > 0, 60), "the browser keeps a copy")
    s.pg.wait_for_timeout(3000)
    as_ada(lambda: share("remove"))
    refused()
    r.go(fid)
    r.res["her own copy is on the page"] = r.has(PAGE) and r.has(KEPT, 10)

    def again():
        r.js(r.rq.delete(f"{s.base}/api/users?username={u}"), "the account is removed")
        new_account()
    as_ada(again)
    refused()
    r.go(fid)
    r.res["the later account: the page"] = r.has(PAGE)
    r.res["the later account: no copy"] = r.lacks(KEPT)
    s.shot("docs-account")
    s.need(s.pg.evaluate(COPIES) == 1, "the first one's copy is still in the browser")
    s.pg.evaluate("""([u, f]) => { const k = Object.keys(localStorage).find(k => k.startsWith('starbase.unsent.')), v = localStorage.getItem(k);
        for (const old of [`starbase.unsent.docs/${u}/${f}/earlier`, `starbase.unsent.docs.${u}.${f}`]) localStorage.setItem(old, v); }""", [u, fid])
    r.go(fid)
    r.res["copies without an account: not on the page"] = r.has(PAGE) and r.lacks(KEPT)
    r.res["and not deleted"] = s.pg.evaluate(COPIES) == 3
    s.pg.unroute_all()
    as_ada(lambda: share("edit"))
    r.go(fid)
    r.res["they are offered once it is open"] = r.has(asks, 30) and PAGE not in r.targets()
    left = lambda: s.pg.evaluate("Object.keys(localStorage).filter(k => k.startsWith('starbase.unsent.'))")  # noqa: E731
    for n in (2, 1):  # one question for each of the two; a press in the bar's first moment is not taken
        for _ in range(4):
            if len(left()) > n and r.has(asks, 5):
                r.press(asks)
                s.pg.wait_for_timeout(1500)
    print("  left:", left(), flush=True)
    r.res["the first account's copy is not offered"] = r.lacks(asks)
    r.res["and stays"] = len(left()) == 1 and "//account/" in left()[0]


def typed(r):
    s, fid = r.s, r.make()
    r.delete(fid)
    held, hold = [], [True]
    s.pg.route(re.compile(rf"/api/files/{fid}(\?.*)?$"), lambda route: held.append(route) if hold[0] else route.continue_())
    r.go(fid)
    s.need(s.wait_for(lambda: held, 20), "the read is held")
    before = r.names()
    r.type("EARLY")
    s.shot("sheets-opening")
    hold[0] = False
    for h in held:
        h.continue_()
    r.res["it is said"] = r.has(PAGE)
    s.pg.wait_for_timeout(6000)
    r.res["nothing kept of it is sent"] = r.names() == before


def person(r):
    """A new person: no boards or notebooks but the ones made here."""
    s = r.s
    u, p = "nia" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
    r.js(r.rq.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=J), "a new person")
    s.ctx.clear_cookies()
    s.sign_in(u, p)


def kanban(r):
    s = r.s
    person(r)
    fid = r.js(r.rq.post(f"{s.base}/api/new?kind=board&name={r.stem}&folder=&token={r.stem}"), "board made")["id"]
    k = lambda key: s.snapshot(f"home.kanban.{key}")  # noqa: E731
    if r.case == "gone":
        r.delete(fid)
        s.open(path=f"/?test&board={fid}")
        r.res["it is said"] = r.has(PAGE)
        s.shot("kanban-gone")
        r.res["as not there"] = k("notHere") == "NotHere" and not k("open")
        r.res["in Kanban"] = s.snapshot("home.top.app") == "kanban"
        r.res["the address keeps it"] = f"board={fid}" in s.pg.url
        r.press(HOME)
        r.res["the button leads to the boards"] = bool(s.wait_for(lambda: PAGE not in r.targets() and "board=" not in s.pg.url, 10))
        r.res["still in Kanban"] = s.snapshot("home.view") == {"kind": "board"}
        s.shot("kanban-boards")
        return
    if r.case == "later":
        make = lambda n: r.js(r.rq.post(f"{s.base}/api/new?kind=board&name={r.stem}-{n}&folder=&token={r.stem}-{n}"), "board made")["id"]  # noqa: E731
        goto = lambda i: s.pg.evaluate("id => { const u = new URL(location.href); u.searchParams.set('board', id); history.pushState(null, '', u); dispatchEvent(new PopStateEvent('popstate')); }", i)  # noqa: E731
        s.open(path=f"/?test&board={fid}")
        s.need(s.wait_for(lambda: k("open") and k("id") == fid, 30), "the first board is open")
        s.pg.wait_for_timeout(3000)
        late = make("late")
        goto(late)
        r.res["one made since the list came opens"] = bool(s.wait_for(lambda: k("open") and k("id") == late, 20))
        r.delete(fid)
        goto(secrets.token_hex(8))
        r.res["one that isn't there: said"] = r.has(PAGE) and k("notHere") == "NotHere"
        s.pg.route(re.compile(r"/api/files(\?.*)?$"), lambda route: route.fulfill(status=500, body='{"error":"disk full"}', headers=J))
        goto(secrets.token_hex(8))
        r.res["the list can't be read: not called gone"] = bool(s.wait_for(lambda: "Trouble" in (k("notHere") or ""), 20))
        s.pg.unroute_all()
        r.press(AGAIN)
        r.res["asked again"] = bool(s.wait_for(lambda: k("notHere") == "NotHere", 20))
        return
    s.pg.route(re.compile(r"/api/files(\?.*)?$"), lambda route: route.fulfill(status=500, body='{"error":"disk full"}', headers=J))
    s.open(path=f"/?test&board={fid}")
    r.res["it is said that the list failed"] = r.has("page:error:retry")
    s.shot("kanban-away")
    r.res["not called gone"] = r.lacks(PAGE)
    s.pg.unroute_all()
    r.press("page:error:retry")
    r.res["then it opens"] = bool(s.wait_for(lambda: k("open") and k("id") == fid, 20))


def notes(r):
    s = r.s
    person(r)
    mk = lambda n: r.js(r.rq.post(s.base + "/api/notes", data=json.dumps({"name": n}), headers=J), "notebook made")["id"]  # noqa: E731
    a, b = mk("Alpha"), mk("Beta")
    n = lambda key: s.snapshot(f"home.notes.{key}")  # noqa: E731
    if r.case == "gone":
        r.delete(b)
        s.open(path=f"/?test&notes={b}")
        r.res["it is said"] = r.has(PAGE)
        s.shot("notes-gone")
        r.res["no other notebook opens"] = n("notHere") == "NotHere" and n("id") != a
        r.press(HOME)
        r.res["the button opens Notes"] = bool(s.wait_for(lambda: PAGE not in r.targets() and n("id") == a, 15))
        return
    if r.case == "away":
        s.pg.route(re.compile(r"/api/notes(\?.*)?$"), lambda route: route.abort())
        s.open(path=f"/?test&notes={b}")
        r.res["the shelf says so"] = r.has("empty:notes-unreachable", 20)
        s.shot("notes-away")
        r.res["not called gone"] = r.lacks(PAGE)
        s.pg.unroute_all()
        r.press("empty:Try again")
        r.res["then the right one opens"] = bool(s.wait_for(lambda: n("id") == b, 60))
        return
    s.open(path=f"/?test&notes={b}")
    s.need(s.wait_for(lambda: n("id") == b, 30), "Beta is open")
    s.pg.evaluate("id => { const u = new URL(location.href); u.searchParams.set('notes', id); history.pushState(null, '', u); dispatchEvent(new PopStateEvent('popstate')); }", a)
    s.need(s.wait_for(lambda: n("id") == a, 30), "Alpha is open")
    r.delete(b)
    s.pg.evaluate("history.back()")
    r.res["it is said"] = r.has(PAGE)
    s.shot("notes-back")
    r.res["no notebook in its place"] = n("notHere") == "NotHere" and n("id") != a


def pictures(r):
    s = r.s
    for dark in (False, True):
        tone = "dark" if dark else "light"
        for app in EDITORS:
            r.app, r.stem = app, f"c647-pic-{secrets.token_hex(3)}"
            fid = r.make()
            r.delete(fid)
            r.go(fid)
            s.ensure_theme(dark)
            r.res[f"{app} {tone}"] = r.has(PAGE)
            s.shot(f"{app}-gone-{tone}")
        for app, what in (("kanban", "board"), ("notes", "notes")):
            s.open(path=f"/?test&{what}={secrets.token_hex(8)}")
            s.ensure_theme(dark)
            r.res[f"{app} {tone}"] = r.has(PAGE)
            s.shot(f"{app}-gone-{tone}")


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for name in pos[1].split(",") if len(pos) > 1 else CASES:
        app, _, case = name.partition(":")
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots") as s:
                with s.setup():
                    s.sign_in("ada")
                r = Run(s, app, case)
                res = r.res
                {"kanban": kanban, "notes": notes, "pictures": pictures}.get(app, globals().get(case))(r)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {name}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {name} {res}", flush=True)
        fails += not ok
        time.sleep(1)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
