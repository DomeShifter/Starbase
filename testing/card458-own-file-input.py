#!/usr/bin/env python3
"""Card 458 real input, Docs and Slides: only a tab's own file is saved into that file.
ada has Report open and types; then, within the 2 s before the save made by itself:
  open : Ctrl+O. WANTED: no file picker; the browser asks before leaving (she stays), Report gets her last
         words, and with everything saved Ctrl+O goes to Drive. BEFORE THE FIX: the picker, and the picked
         file goes on the page (what then happens to Report is printed).
  drop : another document is dropped on the page, and she types on. WANTED: Report stays on the page and gets
         all her words, none of the other file's; she is told to add it to Drive.
  list : (Docs) a .csv is dropped. WANTED: the same words, nothing changes.
  picture : a picture is dropped. WANTED: it is in the file, as before.
  made : the engine makes another document by itself (as mail merge does). WANTED: as drop, she is told
         that this doesn't work here (Docs), or that only one file can be open (Slides).
  failing : as made, while saves fail (500), then work again. WANTED: her words are saved, no copy.
  damaged : (Slides) Report is cut in half on the server. WANTED: she is told it couldn't be opened, and whatever
         she does to the empty page, by itself or with Ctrl+S nothing is saved over it.
  locked : (Docs) Report gets a password, and is closed by the engine. WANTED: the password is asked for, and
         the question stays; after Cancel she is told; opened again it asks again, and stays; the right password
         opens it, and what she types is saved, still locked.
  show : (Slides) Ctrl+O while a slideshow runs. WANTED: nothing happens, the show goes on.
Every "nothing of the other file" check has its control: the same read finds her own words in the same file.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [app:case,…]."""
import base64, html, io, json, os, re, secrets, subprocess, sys, time, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = [f"docs:{c}" for c in ("open", "drop", "list", "picture", "made", "failing", "locked")] + [f"slides:{c}" for c in ("open", "drop", "picture", "made", "failing", "damaged", "show")]
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
TO_DRIVE = "To open this file, add it to Drive first."
ONE_HERE = {"docs": "Mail merge and labels", "slides": "Only one file can be open in a tab"}
KIND = {"docs": ("doc", "docx", "word/document.xml"), "slides": ("slides", "pptx", "ppt/slides/slide1.xml")}
BOX = """<p:sp><p:nvSpPr><p:cNvPr id="99" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1219200" y="1371600"/>\
<a:ext cx="9753600" cy="702000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p>\
<a:pPr algn="ctr"/><a:r><a:rPr lang="en-GB" sz="4000"/><a:t>WORDS</a:t></a:r></a:p></p:txBody></p:sp></p:spTree>"""


def words(b, app):
    """All the text in the file (raises when it is not one: never an empty answer)."""
    z = zipfile.ZipFile(io.BytesIO(b))
    names = [n for n in z.namelist() if (n == "word/document.xml" if app == "docs" else re.match(r"ppt/slides/slide\d+\.xml$", n))]
    assert names, "no text part"
    return " ".join(html.unescape("".join(re.findall(r"<[wa]:t(?: [^>]*)?>([^<]*)<", z.read(n).decode()))) for n in names)


def with_words(b, app, text):
    """The blank file `b` with `text` in it."""
    old, new = (b"<w:body>", b"<w:body><w:p><w:r><w:t>" + text.encode() + b"</w:t></w:r></w:p>") if app == "docs" else (b"</p:spTree>", BOX.replace("WORDS", text).encode())
    src, out = zipfile.ZipFile(io.BytesIO(b)), io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            d = src.read(i.filename)
            if i.filename == KIND[app][2]:
                assert d.count(old) == 1, f"{old!r} is there {d.count(old)} times"
                d = d.replace(old, new)
            z.writestr(i, d)
    return out.getvalue()


class Page:
    def __init__(self, s, app, case):
        self.s, self.app, self.case, self.res = s, app, case, {}
        self.fail, self.puts, self.pickers, self.asked = False, [], [], []
        kind, self.ext, _ = KIND[app]
        self.stem = f"c458-{case}-{secrets.token_hex(3)}"
        r = s.ctx.request.post(f"{s.base}/api/new?kind={kind}&name={self.stem}-blank&folder=&token={self.stem}")
        s.need(r.status < 300, "blank made", (r.status, r.text()[:200]))
        blank = s.ctx.request.get(f"{s.base}/api/files/{r.json()['id']}").body()
        self.other = with_words(blank, app, "OTHERFILE")
        self.mine = with_words(blank, app, "REPORT")
        if case == "damaged":
            self.mine = self.mine[: len(self.mine) // 2]
        r = s.ctx.request.post(f"{s.base}/api/files?folder=&name={self.stem}-Report.{self.ext}", data=self.mine)
        s.need(r.status < 300, "Report made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        s.pg.route("**/api/files/**", self.meet)
        s.pg.on("filechooser", lambda c: self.pickers.append(c))
        s.pg.on("dialog", self.answer)
        s.open(app, path=f"/{app}/?file={self.fid}&test")
        if case == "damaged":
            s.need(s.wait_for(lambda: (s.snapshot("documents") or []) and s.snapshot("shell.serverName") != "Presentation", 40), "the page is up")
            s.pg.wait_for_timeout(4000)
            return
        s.need(s.wait_for(lambda: "REPORT" in self.text(), 40), "Report is on the page")
        s.pg.wait_for_timeout(2000)
        self.type("FIRST")
        s.need(s.wait_for(lambda: "FIRST" in self.server(), 40), "typing is saved")

    def answer(self, d):
        """'Leave site?': she stays."""
        self.asked.append(d.type)
        d.dismiss()

    def meet(self, route):
        r = route.request
        if r.method == "PUT" and re.search(r"/api/files/[0-9a-f]+$", r.url):
            self.puts.append(self.fail)
            if self.fail:
                return route.fulfill(status=500, body='{"error":"disk full"}', headers={"content-type": "application/json"})
        return route.continue_()

    def text(self):
        return self.s.snapshot("text" if self.app == "docs" else "shapeDump") or ""

    def bytes(self):
        r = self.s.ctx.request.get(f"{self.s.base}/api/files/{self.fid}")
        assert r.status == 200, f"reading Report: {r.status}"
        return r.body()

    def server(self):
        return words(self.bytes(), self.app)

    def files(self):
        r = self.s.ctx.request.get(self.s.base + "/api/files")
        assert r.status == 200, f"the list: {r.status}"
        return sorted(f["name"] for f in r.json()["files"] if self.stem in f["name"])

    def versions(self):
        r = self.s.ctx.request.get(f"{self.s.base}/api/files/{self.fid}/versions")
        assert r.status == 200, f"versions: {r.status}"
        v = r.json()
        return len(v["versions"] if isinstance(v, dict) else v)

    def notice(self):
        return (self.s.snapshot("shell") or {}).get("notice") or ""

    def type(self, text):
        """`text` at the end of the page's words, unsaved for the next 2 s."""
        pg = self.s.pg
        if self.app == "docs":
            r = (self.s.snapshot("shell") or {})["pageRects"][0]
            self.s.click_xy(r[0] + r[2] / 2, r[1] + 120, settle=0.2)
            pg.keyboard.press("Control+End")
            pg.keyboard.type(" " + text)
        else:
            pg.mouse.dblclick(758, 282)
            pg.wait_for_timeout(300)
            pg.keyboard.press("Control+End")
            pg.keyboard.type(" " + text)
            pg.keyboard.press("Escape")
        self.s.need(self.s.wait_for(lambda: text in self.text(), 5, 0.1), f"{text} is on the page")

    def drop(self, name, data):
        """A file from the computer dropped in the middle of the page."""
        self.s.pg.evaluate("""([name, b64]) => {
            const bytes = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
            const t = new DataTransfer(); t.items.add(new File([bytes], name));
            const c = document.querySelector('canvas'), r = c.getBoundingClientRect();
            for (const kind of ['dragenter', 'dragover', 'drop'])
                c.dispatchEvent(new DragEvent(kind, {bubbles: true, cancelable: true, dataTransfer: t, clientX: r.x + r.width / 2, clientY: r.y + r.height / 2}));
        }""", [name, base64.b64encode(data).decode()])

    def on_page(self, kind):
        """The picker of the old way: gives it the other file."""
        s = self.s
        for _ in range(20):
            if self.pickers:
                self.pickers[-1].set_files({"name": "Other." + self.ext, "mimeType": "application/octet-stream", "buffer": self.other})
                return True
            box = s.pg.query_selector("input[type=file]")
            if box:
                box.set_input_files({"name": "Other." + self.ext, "mimeType": "application/octet-stream", "buffer": self.other})
                for b in s.pg.query_selector_all("button"):
                    if (b.text_content() or "").strip().lower() == "ok":
                        b.click()
                return True
            s.pg.wait_for_timeout(250)
        return False

    def end(self, *wanted):
        """Her words are in Report, the other file's are not, and there is no second file."""
        s, res = self.s, self.res
        res["her words are saved"] = bool(s.wait_for(lambda: all(w in self.server() for w in wanted), 30))
        s.pg.wait_for_timeout(5000)
        t = self.server()
        res["nothing of the other file"] = "REPORT" in t and "OTHERFILE" not in t
        res["Report is on the page"] = all(w in self.text() for w in ("REPORT", *wanted)) and "OTHERFILE" not in self.text()
        res["no other file made"] = len(self.files()) == 2
        print(f"  Report={t!r} page={self.text()[:120]!r} title={(s.snapshot('shell') or {}).get('title')!r} versions={self.versions()} files={self.files()} notice={self.notice()!r}", flush=True)


def opened(p):
    s, res = p.s, p.res
    p.type("LAST")
    s.pg.keyboard.press("Control+o")
    picked = p.on_page("open")
    res["no file picker"] = not picked
    if picked:
        s.pg.wait_for_timeout(1500)
        print(f"  BEFORE THE FIX: after the picker the page has {p.text()[:80]!r}", flush=True)
        s.pg.keyboard.type("MORE")
        return p.end("LAST")
    res["asked before leaving"] = "beforeunload" in p.asked and f"file={p.fid}" in s.pg.url
    p.end("LAST")
    s.shot(f"{p.app}-open")
    s.pg.keyboard.press("Control+o")
    s.pg.wait_for_timeout(4000)
    res["then it goes to Drive"] = f"/{p.app}/" not in s.pg.url


def dropped(p):
    s = p.s
    p.type("LAST")
    p.drop("Other." + p.ext, p.other)
    p.res["she is told"] = bool(s.wait_for(lambda: TO_DRIVE in p.notice(), 10, 0.2))
    s.shot(f"{p.app}-drop")
    p.type("MORE") if p.res["she is told"] else s.pg.keyboard.type("MORE")
    p.end("LAST", "MORE")


def dropped_list(p):
    p.type("LAST")
    p.drop("people.csv", b"Name,Town\nAnn,Leeds\n")
    p.res["she is told"] = bool(p.s.wait_for(lambda: TO_DRIVE in p.notice(), 10, 0.2))
    p.end("LAST")


def picture(p):
    def pictures():
        return [n for n in zipfile.ZipFile(io.BytesIO(p.bytes())).namelist() if "/media/" in n]

    p.type("LAST")
    p.s.need(not pictures(), "no picture yet")
    p.drop("dot.png", PNG)
    p.res["the picture is in the file"] = bool(p.s.wait_for(pictures, 30))
    p.res["not told anything"] = TO_DRIVE not in p.notice()
    t = p.server()
    p.res["with her words"] = "LAST" in t and "REPORT" in t


def made(p):
    s, failing = p.s, p.case == "failing"
    if failing:
        p.fail = True
    p.type("LAST")
    if failing:
        s.need(s.wait_for(lambda: True in p.puts, 20, 0.2), "a save failed")
        p.type("LATER")
    s.hook("file.new")
    p.res["she is told"] = bool(s.wait_for(lambda: ONE_HERE[p.app] in p.notice(), 10, 0.1))
    s.shot(f"{p.app}-{p.case}")
    p.type("MORE") if p.res["she is told"] else s.pg.keyboard.type("MORE")
    p.fail = False
    p.end(*(["LAST", "LATER", "MORE"] if failing else ["LAST", "MORE"]))


def damaged(p):
    s, res = p.s, p.res
    # The line in the title row, not the save state's tooltip.
    res["she is told"] = bool(s.wait_for(lambda: "Couldn't open the presentation" in p.notice(), 10, 0.2))
    s.pg.wait_for_timeout(500)
    s.shot(f"{p.app}-damaged")
    s.hook("slide.new")
    s.need(s.wait_for(lambda: any(d["dirty"] for d in s.snapshot("documents") or []), 5, 0.1), "the empty page has a change")
    s.pg.wait_for_timeout(6000)
    s.pg.keyboard.press("Control+s")
    s.pg.wait_for_timeout(4000)
    res["no save was sent"] = not p.puts
    res["the file has its bytes"] = p.bytes() == p.mine
    res["no other file made"] = len(p.files()) == 2
    res["it is still said"] = "Couldn't open the presentation" in p.notice()
    print(f"  said={p.notice()!r} versions={p.versions()} files={p.files()}", flush=True)


def locked(p):
    s, res = p.s, p.res
    page = lambda: (s.snapshot("shell") or {}).get("page")  # noqa: E731
    why = "it needs its password"

    def asked(what, secs):
        """The question is open, and stays: closed by itself, the page would be 'not opened'."""
        s.need(s.wait_for(lambda: page() == "returning", 20, 0.1), f"{what}: the file is read again")
        seen = set()
        for _ in range(secs * 4):
            s.pg.wait_for_timeout(250)
            seen.add((page(), why in p.notice()))
        s.shot(f"docs-locked-{what}")
        res[f"{what}: the question stays"] = seen == {("returning", False)}
        print(f"  {what}: {sorted(seen, key=str)} notice={p.notice()!r}", flush=True)

    def answered(what):
        s.pg.keyboard.type("pw", delay=60)
        s.pg.keyboard.press("Enter")
        res[f"{what}: the password opens it"] = bool(s.wait_for(lambda: page() == "live" and "FIRST" in p.text(), 20, 0.2))

    with s.setup():
        s.hook("file.save", password="pw")
        s.need(s.wait_for(lambda: p.bytes()[:2] != b"PK", 30), "Report is locked now")
        s.pg.wait_for_timeout(3000)
        before = p.bytes()
        s.need(page() == "live", "control: Report is on the page", page())
    s.hook("file.close", force=True)
    asked("closed", 6)
    s.pg.keyboard.press("Escape")
    res["cancelled: she is told"] = bool(s.wait_for(lambda: page() == "not opened" and why in p.notice(), 10, 0.2))
    s.open("docs", path=f"/docs/?file={p.fid}&test")
    asked("again", 6)
    answered("again")
    s.hook("file.close", force=True)
    asked("closed-again", 6)
    answered("closed-again")
    res["nothing saved by that"] = p.bytes() == before
    p.type("AFTER")
    res["her words are saved, still locked"] = bool(s.wait_for(lambda: p.bytes() != before, 30)) and p.bytes()[:2] != b"PK"
    res["no other file made"] = len(p.files()) == 2


def show(p):
    s, res = p.s, p.res
    s.hook("show.fromStart")
    s.need(s.wait_for(lambda: s.snapshot("showing"), 10, 0.2), "the show runs")
    s.pg.keyboard.press("Control+o")
    s.pg.wait_for_timeout(3000)
    res["the show goes on"] = f"file={p.fid}" in s.pg.url and bool(s.snapshot("showing"))
    res["nothing was asked or picked"] = not p.pickers and "beforeunload" not in p.asked
    s.hook("show.end")
    s.need(s.wait_for(lambda: not s.snapshot("showing"), 10, 0.2), "the show has ended")
    s.pg.keyboard.press("Control+o")
    s.pg.wait_for_timeout(4000)
    res["after it Ctrl+O goes to Drive"] = f"/{p.app}/" not in s.pg.url


def smoke(p):
    """The page still takes a click, typing and the wheel."""
    p.type("SMOKE")
    p.res["smoke: typing is saved"] = bool(p.s.wait_for(lambda: "SMOKE" in p.server(), 30))
    if p.app == "docs":
        top = (p.s.snapshot("shell") or {})["pageRects"][0][1]
        subprocess.run(["xdotool", "click", "--repeat", "5", "5"], check=False)
        p.s.pg.wait_for_timeout(800)
        p.res["smoke: the page scrolls"] = p.s.snapshot("shell")["pageRects"][0][1] < top


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for name in pos[1].split(",") if len(pos) > 1 else CASES:
        app, case = name.split(":")
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.sign_in("ada")
                    p = Page(s, app, case)
                res = p.res
                {"open": opened, "drop": dropped, "list": dropped_list, "picture": picture, "damaged": damaged, "locked": locked, "show": show}.get(case, made)(p)
                if case == "drop" and all(res.values()):
                    smoke(p)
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
