#!/usr/bin/env python3
"""Card 429 real input: until the file is on the page nothing can be typed or saved, and a file that can't be
opened says so and is never saved over.
  early : the file's read is held for 8 s; meanwhile ada double-clicks on the slide and types. WANTED: a loading
      sign, nothing changed, nothing saved, the words say why; then the file comes as it is, is not saved by
      itself, and her next edit is saved once, on top of the file.
  long : the same with 35 s, in which nothing is asked twice.
  quick : an ordinary opening. WANTED: "View only" and a message are never seen. (The
      loading sign may show when this opening takes over 0.4 s; what was seen is printed, not judged.)
  hidden : the file arrives while another tab is in front: it is there when she comes back.
  viewer, commenter : bob opens it. WANTED: the file, read only, nothing sent.
  damaged, password, missing, cut : the file can't be opened (cut: its read is cut off once). WANTED: that is
      said and stays; typing does nothing; nothing is ever saved.
  new : a new presentation can be changed at once.
  docs, sheets : the same early typing in the other two apps (Sheets sends its edits another way than a PUT, so
      there it is the file that is compared).
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import html, io, json, os, re, secrets, sys, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["early", "long", "quick", "hidden", "viewer", "commenter", "damaged", "password", "missing", "cut", "new", "docs", "sheets"]
J = {"content-type": "application/json"}
APPS = {"docs": ("docx", "/docs/", "document"), "sheets": ("xlsx", "/", "sheet")}
OLE = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1" + b"\0" * 4088  # how an Office file with a password starts


def titled(b):
    """A new presentation with one text box, TITLE, on its slide."""
    box = """<p:sp><p:nvSpPr><p:cNvPr id="99" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1219200" y="1371600"/>\
<a:ext cx="9753600" cy="702000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p>\
<a:pPr algn="ctr"/><a:r><a:rPr lang="en-GB" sz="4000"/><a:t>TITLE</a:t></a:r></a:p></p:txBody></p:sp></p:spTree>"""
    src, out, hits = zipfile.ZipFile(io.BytesIO(b)), io.BytesIO(), 0
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            d = src.read(i.filename)
            if i.filename == "ppt/slides/slide1.xml":
                hits += d.count(b"</p:spTree>")
                d = d.replace(b"</p:spTree>", box.encode())
            z.writestr(i, d)
    assert hits == 1, "no slide to put the title on"
    return out.getvalue()


def words(b):
    """Every word in an Office file's own parts (raises when it is not one: never an empty answer)."""
    z = zipfile.ZipFile(io.BytesIO(b))
    names = sorted(n for n in z.namelist() if re.fullmatch(r"(ppt/slides/slide\d+|word/document|xl/sharedStrings|xl/worksheets/sheet\d+)\.xml", n))
    assert names, "no content in the file"
    return " | ".join(html.unescape("".join(re.findall(r"<(?:a:|w:)?(?:t|v)(?: [^>]*)?>([^<]*)<", z.read(n).decode()))) for n in names)


class File:
    def __init__(self, s, case):
        self.s, self.case, self.res = s, case, {}
        self.puts, self.gets, self.held = [], 0, []
        self.hold = self.cut = False
        self.stem = f"c429-{case}-{secrets.token_hex(3)}"
        self.ext, self.at, kind = APPS.get(case, ("pptx", "/slides/", "slides"))
        self.owner = s.ctx.request
        if s.user != "ada":
            self.owner = s.pw.request.new_context()
            r = self.owner.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
            s.need(r.status == 200, "ada signed in", r.status)
        kind = {"docs": "doc", "sheets": "sheet"}.get(case, "slides")
        blank = self.ask("POST", f"/api/new?kind={kind}&name={self.stem}-blank&folder=&token={self.stem}").json()["id"]
        data = self.ask("GET", f"/api/files/{blank}").body()
        if self.ext == "pptx" and case != "new":
            data = titled(data)
        if case == "damaged":
            data = b"PK\x03\x04 this is not a presentation" * 40
        if case == "password":
            data = OLE
        self.fid = blank if case == "new" else self.ask("POST", f"/api/files?folder=&name={self.stem}.{self.ext}", data=data).json()["id"]
        self.data = self.bytes()
        if case in ("viewer", "commenter"):
            role = {"viewer": "view", "commenter": "comment"}[case]
            self.ask("POST", f"/api/files/{self.fid}/sharing", data=json.dumps({"people": {"bob": role}}), headers=J)
        if case == "missing":
            self.ask("DELETE", f"/api/files/{self.fid}")
        s.pg.route("**/api/files**", self.meet)

    def ask(self, method, path, **kw):
        r = self.owner.fetch(self.s.base + path, method=method, **kw)
        self.s.need(r.status < 300, f"{method} {path.split('?')[0]}", (r.status, r.text()[:200] if r.status >= 300 else ""))
        return r

    def bytes(self):
        return self.ask("GET", f"/api/files/{self.fid}").body()

    def versions(self):
        v = self.ask("GET", f"/api/files/{self.fid}/versions").json()
        return len(v["versions"] if isinstance(v, dict) else v)

    def meet(self, route):
        r = route.request
        mine = r.url.split("?")[0].endswith(f"/api/files/{self.fid}")
        if r.method in ("PUT", "POST") and (mine or "/api/files?" in r.url):
            self.puts.append(r.method)
        if r.method == "GET" and mine:
            self.gets += 1
            if self.cut:
                self.cut = False
                return route.abort()
            if self.hold:
                self.held.append(route)
                return None
        return route.continue_()

    def let_go(self):
        self.hold = False
        n = len(self.held)
        for r in self.held:
            r.continue_()
        self.held = []
        return n

    def open(self):
        self.gets, self.puts = 0, []
        self.s.open("slides", path=f"{self.at}?file={self.fid}&test")

    def shell(self):
        return self.s.snapshot("shell") or {}

    def said(self):
        sh = self.shell()
        return f"{sh.get('notice') or ''} / {sh.get('saved') or ''} / {sh.get('saveIcon') or ''}"

    def dump(self):
        return self.s.snapshot("shapeDump") or ""

    def dirty(self):
        docs = self.s.snapshot("documents")
        assert docs is not None, "the page tells nothing about its presentations"
        return len(docs), any(d["dirty"] for d in docs)

    def waiting(self):
        """The page says that the file is being opened."""
        return "page:loading" in (self.s.snapshot("targets") or {})

    def try_to_edit(self):
        """What somebody does who doesn't wait: a click, a double-click, letters, a right-click."""
        k, m = self.s.pg.keyboard, self.s.pg.mouse
        m.click(758, 420)
        m.dblclick(758, 340)
        self.s.pg.wait_for_timeout(400)
        k.type("EARLY", delay=30)
        self.s.pg.wait_for_timeout(300)
        k.press("Escape")
        m.click(100, 300, button="right")
        self.s.pg.wait_for_timeout(300)
        k.press("Escape")

    def edit(self, text):
        self.s.pg.mouse.dblclick(758, 282)
        self.s.pg.wait_for_timeout(500)
        self.s.pg.keyboard.press("Control+End")
        self.s.pg.keyboard.type(text, delay=30)
        self.s.pg.wait_for_timeout(300)
        self.s.pg.keyboard.press("Escape")

    def is_open(self):
        return self.s.wait_for(lambda: self.shell().get("serverName") and "TITLE" in self.dump(), 40, 0.2)

    def next_edit(self):
        """Work goes on: one edit, saved on top of the file, and then quiet."""
        self.edit("AFTER")
        self.s.need("AFTER" in self.dump(), "an ordinary edit reaches the slide")
        ok = self.s.wait_for(lambda: "AFTER" in words(self.bytes()), 40)
        self.s.pg.wait_for_timeout(8000)
        t = words(self.bytes())
        print(f"  file={t!r} saves={self.puts}", flush=True)
        self.res["the next edit is saved, on the file"] = bool(ok) and "TITLE" in t and "EARLY" not in t
        self.res["and only once"] = len(self.puts) == 1


def early(f):
    """early, long."""
    s, secs = f.s, 35 if f.case == "long" else 8
    before = f.versions()
    f.hold = True
    f.open()
    s.need(s.wait_for(lambda: len(f.held) == 1, 20, 0.2), "the file was asked for")
    f.res["a loading sign"] = f.waiting()
    s.shot(f"{f.case}-waiting")
    f.try_to_edit()
    print("  meanwhile:", f.dirty(), "slides", s.snapshot("slides"), "EARLY typed:", "EARLY" in f.dump(), "| said:", f.said(), flush=True)
    f.res["nothing could be changed"] = f.dirty() == (1, False) and "EARLY" not in f.dump()
    f.res["and that is said"] = "isn't open yet" in f.said()
    f.res["not called view only"] = "view" not in f.said().lower()
    s.shot(f"{f.case}-typed")
    s.pg.wait_for_timeout(secs * 1000)
    f.res["asked once"] = f.gets == 1 and f.let_go() == 1
    f.res["the file comes"] = bool(f.is_open())
    f.res["the sign and the words go"] = bool(s.wait_for(lambda: not f.waiting() and "isn't open yet" not in f.said(), 5, 0.2))
    s.pg.wait_for_timeout(9000)
    print("  after:", f.dirty(), "saves", f.puts, "versions", before, f.versions(), "same bytes:", f.bytes() == f.data, flush=True)
    f.res["not saved by itself"] = f.puts == [] and f.bytes() == f.data
    f.res["one presentation, unchanged"] = f.dirty() == (1, False)
    s.shot(f"{f.case}-open")
    f.next_edit()


def quick(f):
    s = f.s
    # Every 30 ms from the first moment: what the page shows while it opens.
    s.pg.add_init_script("""window.seen=[];setInterval(async()=>{const h=window.starslides;if(!h)return;
      const a=JSON.parse(await h.wait(h.state())).ok;if(!a)return;const x=a.shell;
      seen.push([x.saveIcon,!!x.viewOnly,x.notice||'','page:loading' in (a.targets||{}),!!x.serverName])},30)""")
    f.open()
    s.need(f.is_open(), "opened")
    s.pg.wait_for_timeout(3000)
    seen = s.pg.evaluate("window.seen")
    kinds = sorted({json.dumps(x) for x in seen})
    print("  seen:", len(seen), *kinds, sep="\n    ", flush=True)
    s.need(len(seen) > 5, "the opening was watched", len(seen))
    f.res["never view only"] = not any(x[1] or "view" in str(x[0]).lower() for x in seen)
    f.res["no message"] = not any(x[2] for x in seen)
    f.res["nothing saved, read once"] = f.puts == [] and f.gets == 1
    f.next_edit()


def hidden(f):
    s = f.s
    f.hold = True
    f.open()
    s.need(s.wait_for(lambda: len(f.held) == 1, 20, 0.2), "the file was asked for")
    other = s.ctx.new_page()
    other.goto("about:blank")
    other.bring_to_front()
    other.wait_for_timeout(1000)
    f.let_go()
    other.wait_for_timeout(5000)
    s.pg.bring_to_front()
    f.res["the file is there"] = bool(f.is_open())
    f.res["nothing saved"] = f.puts == [] and f.dirty() == (1, False)
    f.next_edit()


def reader(f):
    s = f.s
    f.open()
    s.need(f.is_open(), "opened")
    s.pg.wait_for_timeout(3000)
    f.res["read only"] = f.shell().get("viewOnly") is True
    f.edit("EDIT")
    s.pg.wait_for_timeout(5000)
    f.res["nothing sent"] = f.puts == [] and f.bytes() == f.data and f.gets == 1
    s.shot(f.case)


def not_there(f):
    """damaged, password, missing, cut."""
    s = f.s
    f.cut = f.case == "cut"
    want = "Couldn't reach the server" if f.cut else "Couldn't open the presentation"
    f.open()
    f.res["it is said"] = bool(s.wait_for(lambda: want in f.said(), 20, 0.2))
    s.pg.wait_for_timeout(1000)
    f.res["no loading sign any more"] = not f.waiting()
    f.try_to_edit()
    print("  meanwhile:", f.dirty(), "EARLY typed:", "EARLY" in f.dump(), "| said:", f.said(), flush=True)
    f.res["nothing could be changed"] = f.dirty() == (1, False) and "EARLY" not in f.dump()
    s.pg.wait_for_timeout(22000)  # past the time a message stays
    f.res["it is still said"] = want in f.said()
    s.shot(f.case)
    f.res["nothing saved"] = f.puts == [] and (f.case == "missing" or f.bytes() == f.data)
    if f.case == "cut":
        f.open()
        f.res["a reload opens it"] = bool(f.is_open())
        f.next_edit()


def new(f):
    s = f.s
    f.open()
    s.need(s.wait_for(lambda: f.shell().get("serverName"), 40, 0.2), "opened")
    s.hook("slides.textBox")  # a new presentation has no text box; from here on it is all mouse and keys
    m = s.pg.mouse
    m.move(560, 300)
    m.down()
    m.move(900, 400, steps=8)
    m.up()
    s.pg.keyboard.type("EARLY", delay=30)
    f.res["typed at once"] = bool(s.wait_for(lambda: "EARLY" in f.dump(), 5, 0.2))
    s.pg.keyboard.press("Escape")
    f.res["and saved"] = bool(s.wait_for(lambda: "EARLY" in words(f.bytes()), 40))
    s.pg.wait_for_timeout(6000)
    f.res["and then quiet"] = f.dirty() == (1, False)


def other_app(f):
    """docs, sheets."""
    s = f.s
    f.hold = True
    f.open()
    s.need(s.wait_for(lambda: len(f.held) == 1, 20, 0.2), "the file was asked for")
    s.pg.mouse.click(640, 420)
    s.pg.keyboard.type("EARLY", delay=30)
    s.pg.keyboard.press("Enter")
    s.pg.wait_for_timeout(5000)
    snap = json.dumps(s.snapshot())
    print("  meanwhile: EARLY on the page:", "EARLY" in snap, "saves", f.puts, flush=True)
    s.shot(f"{f.case}-waiting")
    f.res["nothing typed, nothing saved"] = "EARLY" not in snap and f.puts == []
    f.let_go()
    s.pg.wait_for_timeout(9000)
    print("  after: saves", f.puts, "file", words(f.bytes())[:80], flush=True)
    f.res["not saved by itself"] = f.puts == [] and f.bytes() == f.data
    s.pg.mouse.click(640, 420)
    s.pg.keyboard.type("AFTER", delay=30)
    s.pg.keyboard.press("Enter")
    ok = s.wait_for(lambda: "AFTER" in words(f.bytes()), 40)
    s.pg.wait_for_timeout(8000)
    print("  then: saves", f.puts, "file", words(f.bytes())[:80], flush=True)
    f.res["the next words are saved, once"] = bool(ok) and "EARLY" not in words(f.bytes()) and (f.case == "sheets" or len(f.puts) == 1)
    s.shot(f"{f.case}-after")


RUN = {"early": early, "long": early, "quick": quick, "hidden": hidden, "viewer": reader, "commenter": reader, "damaged": not_there,
       "password": not_there, "missing": not_there, "cut": not_there, "new": new, "docs": other_app, "sheets": other_app}


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.sign_in("bob" if case in ("viewer", "commenter") else "ada")
                    f = File(s, case)
                res = f.res
                RUN[case](f)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
