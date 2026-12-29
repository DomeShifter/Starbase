#!/usr/bin/env python3
"""Card 667, real browser: a spreadsheet keeps its own format when live editing can't connect (the page then saves it itself).
Cases (each reads the BYTES the server has afterwards):
  csv      : live editing blocked, a word typed in a `;` .csv: still text, the word and the old rows in it, still `;`.
  tsv      : nothing blocked (the server has no live editing for a .tsv): the .tsv stays byte for byte as it was, the word is in
             one .xlsx copy beside it, and what is typed after that goes into that copy.
  xlsx     : live editing blocked: a zip, the word in it.
  close    : as csv, but the tab is left right after typing: what is sent is text. When nothing is sent any more (Firefox), the
             browser has asked first whether to leave, and the file is as it was.
  conflict : as csv, but the file was saved elsewhere meanwhile: theirs stays, the word is in an .xlsx copy that is a zip.
  ods      : live editing blocked: nothing is sent, the file is the same, the page says that it isn't saved and why.
  refused  : the server refuses every save (422): says so and why all the time, each wait between two tries is longer, typing
             tries again within seconds; once the server takes it, all of it is saved.
  loginpage: (card 349) live editing blocked, and something before the server answers each save with its own page (200): the page
             says that it isn't saved and why; once the server answers again, all of it is saved.
  oldpage  : a page from before the repair (its save, and its copy, carry an .xlsx for the .csv): refused once (409), then what
             was typed is in one .xlsx copy, the .csv is the same, and nothing more is sent.
  plus     : + in a .csv: no sheet, a message; "Make an .xlsx copy" opens a copy with what was typed, beside the file, where + works.
  pluslive : the same with live editing on.
  oldsheet : another page, from before this change, adds a sheet over the live line: the .csv keeps its rows, all sheets are in one
             copy, both are told, and what is typed next goes into the .csv.
  several  : live editing blocked, and a .csv that holds a workbook of two sheets (an old Starbase left such files): the page's own save
             writes nothing into it; both sheets and the word are in one .xlsx copy beside it.
  severallive: the same with live editing on, three words with a pause after each: one copy with all of it, the page isn't reset, and
             it says that the .csv isn't saved.
  undosheet: such a file, live: the second sheet is deleted and Ctrl+Z brings it back: both sheets and the word are in a copy.
  blankleft: such a file whose first sheet is blank, live: the other one is deleted: the .csv stays byte for byte as it was.
  live     : positive control: live editing works, the server saves the .csv; the page sends no save of its own.
  dates    : (card 668) live editing blocked, a .csv with UK dates in several forms: a word in the first cell changes only that cell,
             and a date typed below is written the way the file writes them.
  dateslive: the same with live editing on.
  cut      : (card 668) a .csv with more columns than a sheet has: it opens to read only and typing changes no byte.
  cutblocked: the same with live editing blocked.
  numbers  : (card 668) live editing blocked, a .csv with codes, prices, percentages and fractions: a word in the first cell and then
             another price change only those two cells.
  numberslive: the same with live editing on.
  manyodd  : (card 668) a .csv with more numbers in odd forms than are remembered: opening it says so.
Run through the browser kit (SBK_BASE / SBK_BROWSER); args: [browser] [case,case]."""
import io, json, os, secrets, sys, time, traceback, urllib.parse, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, SetupError  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CASES = ["csv", "tsv", "xlsx", "close", "conflict", "ods", "refused", "loginpage", "oldpage", "plus", "pluslive", "oldsheet", "several", "severallive", "undosheet", "blankleft", "live", "dates", "dateslive", "cut", "cutblocked", "numbers", "numberslive", "manyodd"]
J = {"content-type": "application/json"}
# Every line to the server fails, as behind a proxy that doesn't let WebSockets through.
BLOCK = "(()=>{const W=WebSocket;window.__tries=0;window.WebSocket=class extends W{constructor(u,...a){window.__tries++;super('ws://127.0.0.1:9/none',...a)}}})()"
CSV = b"name;amount\r\nrent;1200\r\nfood;300\r\n"
DATES = b"Day,Due,Seen,Sent\r\n31/05/2026,03/04/2026,2026-03-04,31.5.26\r\n01/06/2026,05/04/2026,2026-12-14,1.6.26\r\n12/11/2026,06/07/2026,2026-01-01,12.11.26\r\n"
NUMBERS = b"Code,Price,Total,Share,Size,Account,Seen,Measured,Spaced\r\n007,1.50,\"1,200.00\",12.5%,5 13/32,12345678901234567890,TRUE,0.30000000000000004, 1.5\r\n0800,2.00,$5.00,7%,3 7/16,1e5,true,1.5e-05,2.5 \r\n2 ,+1.5,$-5.00,5.0 %,1 10/16,- 5,x,12.5e-05,00.5\r\n"
CUT = b"name" + b"," * 16384 + b"last\r\nrent,1200\r\n"
TSV = b"name\tamount\r\nrent\t1200\r\n"


def zipped(parts):
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w") as z:
        for name, text in parts:
            z.writestr(name, text)
    return b.getvalue()


ODS = zipped([
    ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
    ("content.xml", '<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="Sheet1"><table:table-row><table:table-cell office:value-type="string"><text:p>rent</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>'),
])


def workbook(word, second=None):
    """An .xlsx as a page from before the repair sent it for a .csv: the word in A1 (None: a blank sheet). `second`: a word in A1 of a second sheet."""
    words = [word] + ([second] if second else [])
    row = lambda w: f'<row r="1"><c r="A1" t="inlineStr"><is><t>{w}</t></is></c></row>' if w else ""
    ns = "http://schemas.openxmlformats.org/"
    kind = "application/vnd.openxmlformats-officedocument.spreadsheetml."
    head = '<?xml version="1.0" encoding="UTF-8"?>'
    return zipped([
        ("[Content_Types].xml", f'{head}<Types xmlns="{ns}package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="{kind}sheet.main+xml"/>{"".join(f'<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="{kind}worksheet+xml"/>' for i, _ in enumerate(words, 1))}</Types>'),
        ("_rels/.rels", f'{head}<Relationships xmlns="{ns}package/2006/relationships"><Relationship Id="rId1" Type="{ns}officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>'),
        ("xl/workbook.xml", f'{head}<workbook xmlns="{ns}spreadsheetml/2006/main" xmlns:r="{ns}officeDocument/2006/relationships"><sheets>{"".join(f'<sheet name="Sheet{i}" sheetId="{i}" r:id="rId{i}"/>' for i, _ in enumerate(words, 1))}</sheets></workbook>'),
        ("xl/_rels/workbook.xml.rels", f'{head}<Relationships xmlns="{ns}package/2006/relationships">{"".join(f'<Relationship Id="rId{i}" Type="{ns}officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>' for i, _ in enumerate(words, 1))}</Relationships>'),
        *[(f"xl/worksheets/sheet{i}.xml", f'{head}<worksheet xmlns="{ns}spreadsheetml/2006/main"><sheetData>{row(w)}</sheetData></worksheet>') for i, w in enumerate(words, 1)],
    ])


class File:
    def __init__(self, s, ext, content, folder=""):
        self.s, self.ext, self.folder = s, ext, folder
        self.api = s.pw.request.new_context()
        r = self.api.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
        s.need(r.status == 200, "ada signed in", r.status)
        self.stem = "s667-" + secrets.token_hex(4)
        if content is None:
            r = self.api.post(f"{s.base}/api/new?kind=sheet&name={self.stem}&folder=&token={self.stem}")
        else:
            r = self.api.post(f"{s.base}/api/files?name={self.stem}.{ext}&as_is=1&folder={urllib.parse.quote(folder)}", data=content, headers={"content-type": "application/octet-stream"})
        s.need(r.status == 201, "file made", (r.status, r.text()[:200]))
        self.folder = r.json().get("folder") or ""
        s.need(not folder or self.folder == folder, "in its folder", self.folder)
        self.id, self.puts, self.asked = r.json()["id"], [], 0

    def open(self, block=True):
        s = self.s
        s.ctx.clear_cookies()
        s.sign_in("ada")
        s.pg.close()
        s.pg = s.ctx.new_page()
        s.pg.on("dialog", self.leave)
        s.pg.on("request", lambda r: self.puts.append((r.post_data_buffer or b"")[:4]) if r.method == "PUT" and r.url.endswith("/api/files/" + self.id) else None)
        if block:
            s.pg.add_init_script(BLOCK)
        s.open("sheets", path=f"/?file={self.id}&test")
        s.need(s.wait_for(lambda: self.chip() and "Opening" not in self.chip(), 60), "opened")
        if block:
            s.need(s.wait_for(lambda: s.pg.evaluate("window.__tries") >= 3, 30), "live editing gave up after three tries")
        s.pg.wait_for_timeout(2500)
        return self

    def leave(self, d):
        self.asked += 1
        d.accept()

    def header(self):
        st = self.s.snapshot() or {}
        return st.get("header") or (st.get("shell") or {}).get("header") or {}

    def chip(self):
        return self.header().get("chip") or ""

    def more(self):
        return " / ".join(self.header().get("more") or [])

    def type(self, word):
        self.s.click_xy(300, 300)
        self.s.pg.keyboard.type(word, delay=25)
        self.s.pg.keyboard.press("Enter")

    def bytes(self, id=None):
        r = self.api.get(f"{self.s.base}/api/files/{id or self.id}")
        self.s.need(r.status == 200, "read back", r.status)
        return r.body()

    def put(self, content):
        tag = self.api.get(f"{self.s.base}/api/files/{self.id}").headers["etag"]
        r = self.api.put(f"{self.s.base}/api/files/{self.id}", data=content, headers={"if-match": tag, "content-type": "application/octet-stream"})
        self.s.need(r.status == 200, "saved elsewhere", (r.status, r.text()[:200]))

    def copies(self):
        r = self.api.get(f"{self.s.base}/api/files").json()["files"]
        return [x for x in r if x["name"] != f"{self.stem}.{self.ext}" and self.stem in x["name"]]

    def saved(self, before, secs=45, page=True):
        ok = self.s.wait_for(lambda: self.bytes_quiet() != before, secs, 1)
        b = self.bytes()
        says = f"{self.chip()!r} ({self.more()})" if page else "(left)"
        print(f"    on the server: {b[:60]!r} ({len(b)} bytes); sent by the page: {self.puts}; the page says {says}", flush=True)
        self.s.need(ok, "something was saved")
        return b

    def bytes_quiet(self):
        return self.api.get(f"{self.s.base}/api/files/{self.id}").body()


def word():
    return "w" + secrets.token_hex(4)


def in_zip(b, w):
    if b[:4] != b"PK\x03\x04":
        return False
    z = zipfile.ZipFile(io.BytesIO(b))
    return any(w.encode() in z.read(n) for n in z.namelist())


def text_kept(res, b, w, sep, rows):
    res["text, no zip"] = b[:2] != b"PK"
    res["the word"] = w.encode() in b
    res["the old rows"] = all(r in b for r in rows)
    res["its separator"] = sep in b


def csv(s, res):
    f = File(s, "csv", CSV).open()
    w = word()
    f.type(w)
    text_kept(res, f.saved(CSV), w, b";", [b"rent;1200", b"food;300"])
    res["sent by the page"] = len(f.puts) >= 1
    w2 = word()
    before = f.bytes()
    s.pg.keyboard.type(w2, delay=25)
    s.pg.keyboard.press("Enter")
    b = f.saved(before)
    res["a second save"] = b[:2] != b"PK" and w.encode() in b and w2.encode() in b
    res["says Saved"] = bool(s.wait_for(lambda: f.chip().startswith("Saved"), 10))


def beside(f, c):
    print(f"    copies {[(c.get('folder'), c['name']) for c in f.copies()]}", flush=True)
    return (c.get("folder") or "") == f.folder


def tsv(s, res):
    f = File(s, "tsv", TSV, new_folder(s)).open(block=False)
    s.pg.wait_for_timeout(5000)
    w = word()
    f.type(w)
    res["a copy"] = bool(s.wait_for(lambda: f.copies(), 45, 1))
    s.pg.wait_for_timeout(1000)
    s.pg.keyboard.press("Escape")  # "Saved as a copy"
    s.pg.wait_for_timeout(1000)
    w2 = word()
    s.pg.keyboard.type(w2, delay=25)
    s.pg.keyboard.press("Enter")
    copies = f.copies()
    res["one .xlsx, beside it"] = len(copies) == 1 and copies[0]["name"].endswith(".xlsx") and beside(f, copies[0])
    res["both words are in it"] = bool(s.wait_for(lambda: all(in_zip(f.bytes(copies[0]["id"]), x) for x in (w, w2)), 30, 1))
    res["still one"] = len(f.copies()) == 1
    res["the .tsv is the same"] = f.bytes() == TSV


def xlsx(s, res):
    f = File(s, "xlsx", None).open()
    before, w = f.bytes(), word()
    f.type(w)
    res["a zip with the word"] = in_zip(f.saved(before), w)


def close(s, res):
    f = File(s, "csv", CSV).open()
    w = word()
    f.type(w)
    s.pg.goto("about:blank")
    if s.wait_for(lambda: f.bytes_quiet() != CSV, 15, 1):
        text_kept(res, f.saved(CSV, 1, page=False), w, b";", [b"rent;1200"])
        return
    print(f"    nothing was sent; asked before leaving: {f.asked}", flush=True)
    res["asked before leaving"] = f.asked > 0


def conflict(s, res):
    f = File(s, "csv", CSV).open()
    theirs = CSV + b"theirs;1\r\n"
    f.put(theirs)
    w = word()
    f.type(w)
    res["a copy"] = bool(s.wait_for(lambda: f.copies(), 45, 1))
    for c in f.copies():
        b = f.bytes(c["id"])
        print(f"    the copy {c['name']!r} holds {b[:8]!r}", flush=True)
        res["an .xlsx that is one, with the word"] = c["name"].endswith(".xlsx") and in_zip(b, w)
    res["theirs stays"] = f.bytes() == theirs


def ods(s, res):
    s.theme = None  # a window "Heads up" (this .ods can't be saved) dims the page at opening
    f = File(s, "ods", ODS).open()
    s.pg.keyboard.press("Escape")
    s.pg.wait_for_timeout(1000)
    f.type(word())
    s.pg.wait_for_timeout(8000)
    print(f"    sent by the page: {f.puts}; the page says {f.chip()!r} ({f.more()})", flush=True)
    s.shot(f"{s.br}-ods")
    res["nothing sent"] = not f.puts
    res["the file is the same"] = f.bytes() == ODS
    res["says so"] = f.chip() == "Can't save"
    res["says why"] = "ODS" in f.more()


def refused(s, res):
    f = File(s, "csv", CSV).open()
    at = []

    def no(r):
        if r.request.method != "PUT":
            return r.continue_()
        at.append(time.monotonic())
        r.fulfill(status=422, body='{"error": "Not like this"}', content_type="application/json")
    s.pg.route(f"**/api/files/{f.id}*", no)
    says = lambda: f.chip() == "Can't save" and "Not like this" in f.more()
    f.type(word())
    res["tried"] = bool(s.wait_for(lambda: at, 30))
    res["says why, all the time"] = s.pg.wait_for_timeout(1500) is None
    for _ in range(19):
        s.pg.wait_for_timeout(1000)
        res["says why, all the time"] &= says()
    gaps = [round(b - a, 1) for a, b in zip(at, at[1:])]
    print(f"    seconds between the tries: {gaps}; the page says {f.chip()!r} ({f.more()})", flush=True)
    res["each wait is longer"] = 2 <= len(gaps) <= 4 and all(b > 1.5 * a for a, b in zip(gaps, gaps[1:])) and gaps[0] >= 1.9
    # Typing asks again within a few seconds, not at every key; and once it goes well, all of it is there.
    n, w = len(at), word()
    f.type(w)
    res["typing tries again soon"] = bool(s.wait_for(lambda: len(at) > n, 8))
    res["typing doesn't try at every key"] = len(at) - n <= 2
    res["the file is the same"] = f.bytes() == CSV
    s.pg.unroute(f"**/api/files/{f.id}*")
    # In the cell below (type() clicks the same cell each time, which would replace the word).
    w2 = word()
    s.pg.keyboard.type(w2, delay=25)
    s.pg.keyboard.press("Enter")
    s.wait_for(lambda: w2.encode() in f.bytes_quiet(), 20, 1)
    b = f.saved(CSV)
    res["saved in the end"] = b[:2] != b"PK" and w.encode() in b and w2.encode() in b
    res["says Saved"] = bool(s.wait_for(lambda: f.chip().startswith("Saved"), 10))


def loginpage(s, res):
    f = File(s, "csv", CSV).open()
    at = []

    def page(r):
        if r.request.method != "PUT":
            return r.continue_()
        at.append(time.monotonic())
        r.fulfill(status=200, body="<html>Sign in</html>", content_type="text/html")
    s.pg.route(f"**/api/files/{f.id}*", page)
    w = word()
    f.type(w)
    s.need(s.wait_for(lambda: at, 30, 0.2), "the save was answered with a page")
    says = lambda: f.chip() == "Can't save" and "something other than Starbase answered. Sign in on the home screen in another tab" in f.more()
    res["says why"] = bool(s.wait_for(says, 10, 0.2))
    print(f"    the page says {f.chip()!r} ({f.more()})", flush=True)
    s.shot(f"{s.br}-loginpage")
    res["never says Saved"] = True
    for _ in range(12):
        s.pg.wait_for_timeout(500)
        res["never says Saved"] &= not f.chip().startswith("Saved")
    res["tried again"] = len(at) >= 2
    res["the file is the same"] = f.bytes() == CSV
    s.pg.unroute(f"**/api/files/{f.id}*")
    res["then saved by itself"] = bool(s.wait_for(lambda: w.encode() in f.bytes_quiet() and f.chip().startswith("Saved"), 45, 1))
    res["no copy"] = f.copies() == []


def oldpage(s, res):
    f = File(s, "csv", CSV).open()
    w, answers, posts = word(), [], []
    old = workbook(w)

    def as_before(r):
        q = r.request
        if q.method == "PUT" and q.url.endswith("/api/files/" + f.id):
            return r.continue_(post_data=old)
        if q.method == "POST" and "/api/files?name=" in q.url:
            posts.append(q.url)
            return r.continue_(post_data=old)
        r.continue_()
    s.pg.on("response", lambda r: answers.append(r.status) if r.request.method == "PUT" else None)
    s.pg.route("**/api/files*", as_before)
    s.pg.route("**/api/files/**", as_before)
    f.type(w)
    res["a copy"] = bool(s.wait_for(lambda: f.copies(), 45, 1))
    s.pg.wait_for_timeout(1000)
    n = len(answers) + len(posts)
    s.pg.wait_for_timeout(10000)
    copies = f.copies()
    print(f"    answers {answers}, copies {[c['name'] for c in copies]}, sent in the next 10 s: {len(answers) + len(posts) - n}; the page says {f.chip()!r}", flush=True)
    res["refused once"] = answers == [409]
    res["then it stops"] = len(posts) == 1 and len(answers) + len(posts) == n
    res["one .xlsx copy that is one, with the word"] = len(copies) == 1 and copies[0]["name"].endswith(".xlsx") and in_zip(f.bytes(copies[0]["id"]), w)
    res["the file is the same"] = f.bytes() == CSV
    if copies:
        s.pg.unroute("**/api/files*")
        s.pg.unroute("**/api/files/**")
        f.id = copies[0]["id"]
        f.open()
        w2 = word()
        f.type(w2)
        b = f.saved(old)
        res["the copy opens and can be changed"] = in_zip(b, w) and in_zip(b, w2)


def new_folder(s):
    """A folder of ada's own, so that "beside the file" is another place than the top of her files."""
    api = s.pw.request.new_context()
    api.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
    name = "f667-" + secrets.token_hex(4)
    r = api.post(f"{s.base}/api/folders?path=ada&name={name}")
    s.need(r.status < 300, "folder made", (r.status, r.text()[:200]))
    return r.json()["path"]


def press_plus(s):
    h = s.pg.evaluate("innerHeight")
    s.click_xy(PLUS[0], h - PLUS[1])


# A second connection of the same person, saying what an older page's "+" and typing send: the whole new state, here with a second
# sheet like the first in which "rent" is another word. Resolves with the kinds of message heard after it.
OLD_PAGE = """([file, word]) => new Promise((done, no) => {
  const ws = new WebSocket(new URL('api/live', location.href).href.replace(/^http/, 'ws')), heard = [];
  setTimeout(() => done(heard), 12000);
  ws.onerror = () => no(new Error('no line'));
  ws.onopen = () => ws.send(JSON.stringify({t: 'hello', c: {file, build: 'old', client: 'old' + word, protocol: 13}}));
  ws.onmessage = e => {
    const m = JSON.parse(e.data);
    if (m.t !== 'welcome') { heard.push(m.t === 'message' ? m.c.text : m.t); return; }
    const {sheets, ...rest} = m.c.workbook;
    const two = JSON.parse(JSON.stringify(sheets[0]).replaceAll('rent', word));
    two.name = 'Two';
    ws.send(JSON.stringify({t: 'change', c: {cseq: 1, base: m.c.seq, made: m.c.seq, change: {k: 'state', c: {patch: {rest: {...rest, sheets: []}, sheets: [{keep: 0}, {sheet: two}], by: 'home.insertSheet'}}}}}));
  };
})"""
PLUS = (24, 18)  # from the bottom left corner
MADE = "Make an .xlsx copy"


def bar(s):
    return "message-bar:action" in (s.snapshot().get("targets") or {})


def plus(s, res, block=True):
    f = File(s, "csv", CSV, new_folder(s)).open(block=block)
    w = word()
    f.type(w)
    press_plus(s)
    s.shot(f"{s.br}-plus")
    res["no second sheet"] = len(s.snapshot("sheets")) == 1
    res["a message with a button"] = bool(s.wait_for(lambda: bar(s), 4, 0.2))
    s.click_text("message-bar:action")
    res["the copy opens"] = bool(s.wait_for(lambda: f"file={f.id}" not in s.pg.url and "file=" in s.pg.url, 45, 1))
    copies = f.copies()
    res["one .xlsx copy, beside it, with the word"] = len(copies) == 1 and copies[0]["name"].endswith(".xlsx") and beside(f, copies[0]) and in_zip(f.bytes(copies[0]["id"]), w)
    csv_id = f.id
    f.id = copies[0]["id"]
    f.open(block=block)  # opened again with the test hook, which the page's own address leaves out
    press_plus(s)
    res["+ works there"] = bool(s.wait_for(lambda: len(s.snapshot("sheets")) == 2, 10))
    f.id = csv_id
    s.wait_for(lambda: w.encode() in f.bytes_quiet(), 20, 1)
    text_kept(res, f.bytes(), w, b";", [b"rent;1200", b"food;300"])


def pluslive(s, res):
    plus(s, res, block=False)


def oldsheet(s, res):
    f = File(s, "csv", CSV, new_folder(s)).open(block=False)
    w = word()
    f.type(w)
    before = f.saved(CSV, 60)
    # What an older page sends over its live line for "+" and a word on the new sheet: the same steps, from a second connection.
    w2 = word()
    said = s.pg.evaluate(OLD_PAGE, [f.id, w2])
    print(f"    the older page heard: {json.dumps(said)[:600]}", flush=True)
    res["a copy"] = bool(s.wait_for(lambda: f.copies(), 45, 1))
    res["the older page is told"] = any("holds one sheet" in x for x in said)
    copies = f.copies()
    res["one .xlsx copy, beside it"] = len(copies) == 1 and copies[0]["name"].endswith(".xlsx") and beside(f, copies[0])
    b = f.bytes(copies[0]["id"]) if copies else b""
    res["all sheets are in it"] = in_zip(b, w) and in_zip(b, w2)
    res["the .csv is as it was"] = f.bytes() == before
    res["this page shows the .csv again"] = len(s.snapshot("sheets")) == 1
    s.shot(f"{s.br}-oldsheet")
    s.pg.keyboard.press("Escape")
    s.pg.wait_for_timeout(1000)
    w3 = word()
    s.pg.keyboard.type(w3, delay=25)
    s.pg.keyboard.press("Enter")
    b = f.saved(before, 60)
    text_kept(res, b, w3, b";", [b"rent;1200", w.encode()])
    res["still one copy"] = len(f.copies()) == 1


def several(s, res):
    one, two, w = word(), word(), word()
    was = workbook(one, two)
    f = File(s, "csv", was, new_folder(s)).open()
    s.need(len(s.snapshot("sheets")) == 2, "two sheets are open")
    f.type(w)
    res["a copy"] = bool(s.wait_for(lambda: f.copies(), 45, 1))
    s.pg.wait_for_timeout(6000)
    copies = f.copies()
    res["one .xlsx copy, beside it"] = len(copies) == 1 and copies[0]["name"].endswith(".xlsx") and beside(f, copies[0])
    b = f.bytes(copies[0]["id"]) if copies else b""
    res["all of it is in it"] = all(in_zip(b, x) for x in (one, two, w))
    res["nothing sent into the .csv"] = not f.puts and f.bytes() == was
    res["says Saved, of the copy"] = f.chip().startswith("Saved")
    s.shot(f"{s.br}-several")


def old_file(s, one, two):
    was = workbook(one, two)
    f = File(s, "csv", was, new_folder(s)).open(block=False)
    s.need(len(s.snapshot("sheets")) == 2, "two sheets are open")
    return f, was


def close_message(s):
    s.pg.keyboard.press("Escape")
    s.pg.wait_for_timeout(1000)


def delete_second(s):
    s.click_text("tab:Sheet2", button=3)
    s.click_text("Delete")  # the menu's row
    s.pg.wait_for_timeout(500)
    s.click_text("Delete")  # the question's button
    s.need(s.wait_for(lambda: len(s.snapshot("sheets")) == 1, 5, 0.2), "the sheet is deleted")


def severallive(s, res):
    one, two, words = word(), word(), [word() for _ in range(3)]
    f, was = old_file(s, one, two)
    f.type(words[0])
    res["a copy"] = bool(s.wait_for(lambda: f.copies(), 45, 1))
    s.pg.wait_for_timeout(1500)
    s.shot(f"{s.br}-severallive")
    close_message(s)
    for w in words[1:]:
        s.pg.keyboard.type(w, delay=25)
        s.pg.keyboard.press("Enter")
        s.pg.wait_for_timeout(6000)
    copies = f.copies()
    res["one .xlsx copy, beside it"] = len(copies) == 1 and copies[0]["name"].endswith(".xlsx") and beside(f, copies[0])
    b = f.bytes(copies[0]["id"]) if copies else b""
    res["all of it is in it"] = all(in_zip(b, x) for x in (one, two, *words))
    res["the .csv is the same"] = f.bytes() == was
    print(f"    the page says {f.chip()!r} ({f.more()})", flush=True)
    res["says that it isn't saved, and where it is"] = f.chip() == "Can't save" and "holds one sheet" in f.more()


def undosheet(s, res):
    one, two, w = word(), word(), word()
    f, _ = old_file(s, one, two)
    f.type(w)
    s.need(s.wait_for(lambda: f.copies(), 45, 1), "the word is kept")
    s.pg.wait_for_timeout(1500)
    close_message(s)
    old = {c["id"] for c in f.copies()}
    delete_second(s)
    s.need(s.wait_for(lambda: f.bytes_quiet()[:2] != b"PK", 20, 1), "the one sheet left is saved as text")
    s.pg.keyboard.press("Control+z")
    new = lambda: [c for c in f.copies() if c["id"] not in old]
    res["the undo reaches the server: a copy with both sheets"] = bool(s.wait_for(new, 30, 1))
    b = f.bytes(new()[0]["id"]) if new() else b""
    res["all of it is in it"] = all(in_zip(b, x) for x in (one, two, w))
    b = f.bytes()
    res["the .csv holds its one sheet"] = b[:2] != b"PK" and one.encode() in b and w.encode() in b
    s.pg.wait_for_timeout(1500)
    s.shot(f"{s.br}-undosheet")
    res["one new copy"] = len(new()) == 1


def blankleft(s, res):
    two = word()
    f, was = old_file(s, None, two)
    delete_second(s)
    s.pg.wait_for_timeout(8000)
    print(f"    the .csv: {len(was)} bytes, now {len(f.bytes())}; the page says {f.chip()!r} ({f.more()})", flush=True)
    s.shot(f"{s.br}-blankleft")
    res["the .csv is the same"] = f.bytes() == was
    res["says that it isn't saved"] = f.chip() == "Can't save"


def live(s, res):
    f = File(s, "csv", CSV).open(block=False)
    w = word()
    f.type(w)
    text_kept(res, f.saved(CSV, 60), w, b";", [b"rent;1200"])
    res["not sent by the page"] = not f.puts


def go(s, keys, cell):
    """Moves the cursor with the keyboard and waits until it is seen in `cell`. A browser on a busy machine can put a moving
    key and the letter after it in one frame; the grid then drops the letter or leaves the cell after it."""
    for k in keys:
        s.pg.keyboard.press(k)
    s.need(s.wait_for(lambda: cursor(s) == cell, 20, 0.2), f"the cursor is in {cell}", cursor(s))


def cursor(s):
    return (s.snapshot() or {}).get("active")


def first_cell(s):
    s.click_xy(300, 300)
    s.need(s.wait_for(lambda: cursor(s) not in (None, "A1", "A2"), 20, 0.2), "the click has moved the cursor", cursor(s))
    go(s, ["Control+Home"], "A1")


def dates(s, res, block=True):
    s.theme = None  # a window "Heads up" (a column's dates read both ways) dims the page at opening
    f = File(s, "csv", DATES).open(block=block)
    close_message(s)
    w = word()
    first_cell(s)
    s.pg.keyboard.type(w, delay=25)
    s.pg.keyboard.press("Enter")
    b, want = f.saved(DATES, 60), DATES.replace(b"Day", w.encode(), 1)
    res["only the cell is another"] = b == want
    s.pg.wait_for_timeout(1000)
    first_cell(s)
    go(s, ["ArrowDown"] * 4, "A5")
    s.pg.keyboard.type("7/8/2026", delay=25)
    s.pg.keyboard.press("Enter")
    s.wait_for(lambda: b"/2026,,," in f.bytes_quiet(), 45, 1)
    b = f.bytes()
    print(f"    after a new date: {b!r}", flush=True)
    res["a new date in the file's form, nothing else"] = b == want + b"07/08/2026,,,\r\n"
    s.shot(f"{s.br}-dates-{'blocked' if block else 'live'}")


def dateslive(s, res):
    dates(s, res, block=False)


def numbers(s, res, block=True):
    f = File(s, "csv", NUMBERS).open(block=block)
    close_message(s)
    w = word()
    first_cell(s)
    s.pg.keyboard.type(w, delay=25)
    s.pg.keyboard.press("Enter")
    b, want = f.saved(NUMBERS, 60), NUMBERS.replace(b"Code", w.encode(), 1)
    res["only the cell is another"] = b == want
    s.pg.wait_for_timeout(1000)
    first_cell(s)
    go(s, ["ArrowDown", "ArrowRight"], "B2")
    s.pg.keyboard.type("2.555", delay=25)
    s.pg.keyboard.press("Enter")
    s.wait_for(lambda: b"2.555" in f.bytes_quiet(), 45, 1)
    b = f.bytes()
    print(f"    after another price: {b!r}", flush=True)
    res["another price, nothing else"] = b == want.replace(b"1.50", b"2.555", 1)
    s.shot(f"{s.br}-numbers-{'blocked' if block else 'live'}")


def numberslive(s, res):
    numbers(s, res, block=False)


def manyodd(s, res):
    File(s, "csv", CSV).open(block=False)
    many = File(s, "csv", b"a\r\n" + b"".join(b"- %d.25\r\n" % i for i in range(4100)))
    # Not through s.open: the box dims the page, which its check of the theme takes for a dark one.
    s.pg.goto(f"{s.base}/?file={many.id}&test")
    s.wait_for(lambda: (s.snapshot() or {}).get("message"), 60, 1)
    said = json.dumps(s.snapshot().get("message"))
    s.shot(f"{s.br}-manyodd")
    print(f"    the message: {said}", flush=True)
    res["says how many"] = "100 numbers" in said and "unusual way" in said


def cut(s, res, block=False):
    s.theme = None  # the window that says so dims the page
    f = File(s, "csv", CUT).open(block=block)
    s.shot(f"{s.br}-cut-opened-{'blocked' if block else 'live'}")
    s.pg.keyboard.press("Escape")
    s.pg.wait_for_timeout(1000)
    first_cell(s)
    s.pg.keyboard.type(word(), delay=25)
    s.pg.keyboard.press("Enter")
    s.pg.wait_for_timeout(12000)
    print(f"    sent by the page: {f.puts}; the page says {f.chip()!r} ({f.more()})", flush=True)
    s.shot(f"{s.br}-cut-{'blocked' if block else 'live'}")
    res["the file is the same"] = f.bytes() == CUT
    res["nothing sent"] = not f.puts
    res["says so"] = f.chip() == "View only"


def cutblocked(s, res):
    cut(s, res, block=True)


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos.pop(0) if pos and pos[0] in ("chromium", "firefox") else os.environ.get("SBK_BROWSER", "chromium")
    fails = blind = compared = 0
    for case in pos[0].split(",") if pos else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
                globals()[case](s, res)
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
        compared += 1
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
    sys.exit(1 if fails else 3 if blind or not compared else 0)


if __name__ == "__main__":
    main()
