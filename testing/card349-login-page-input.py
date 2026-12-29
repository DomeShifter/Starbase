#!/usr/bin/env python3
"""Card 349 real input: a sign-in page that something before the server answers with 200 is never taken for a save, in Photos and Drive.
(Docs, Slides and Sheets: card418, card417 and card667, cases login*.) Each case saves, is told that nothing was saved and why, and then
saves for real once the server answers again.
  edits  : Photos' editor, Save (Ctrl+S)
  export : Photos' editor, Save a copy
  info   : a title typed in the Info panel
  upload : Drive > Version history > Upload new version
  everydocs, everyslides, everysheets, everyblocked : the usual case. The page answers EVERY request for more than 30 s (saves, what this person
           may do, all of it) and the live line is cut. WANTED: she is told, once and with the reason; when the server answers again
           the words are saved without a click, there is one file, and what she types next is saved too. Sheets with its live line (everysheets)
           sends no saves of its own: it says Offline, and that the changes are only in this tab; everyblocked never has that line.
  nodocs, noslides, noblocked : the same, and the page says no (403) instead of yes. WANTED: the same; she isn't made a viewer.
  copyto : Sheets > a tab's menu > Copy to > New spreadsheet. WANTED: told that it wasn't copied and why, never "was copied"; then it is.
  restoredocs, restoreslides, restoresheets : Version history > Restore. WANTED: told why not, never "was restored"; the file and the page keep
           the newest words, the next edit is saved in the same file; then Restore works; in Sheets its Undo puts the newest words back.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import base64, html, io, json, os, re, secrets, sys, time, traceback, zipfile
from pathlib import Path

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, context_menu, drive_search  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CASES = ["edits", "export", "info", "upload", "everydocs", "everyslides", "everysheets", "everyblocked",
         "nodocs", "noslides", "noblocked", "copyto", "restoredocs", "restoreslides", "restoresheets"]
LONG = 45  # s: the role is asked every 10 s, a failed ask again after 20 s
FOREIGN = "something other than Starbase answered. Sign in on the home screen in another tab"
# As in photos_editor_savecopy_input.py: 96 x 64, one colour.
JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


# Every line to the server; __away cuts those there are and lets no new one through, as the page before the server does.
LINES = """(() => { const W = window.WebSocket, all = []; window.__down = false;
 window.WebSocket = new Proxy(W, { construct(t, a) { const w = window.__down ? new t('ws://127.0.0.1:9/') : new t(...a); all.push(w); return w; } });
 window.__away = on => { window.__down = on; if (on) all.forEach(w => w.close()); return all.length; }; })()"""


class Page:
    """Requests that match `at` (method, address) are answered with a sign-in page while it is set."""

    def __init__(self, s):
        self.s, self.at, self.met = s, None, 0
        self.all, self.asked = False, []  # every request / which ones it answered then
        self.code = 200
        s.pg.route("**/api/**", self.meet)

    def meet(self, route):
        r = route.request
        if self.at and r.method == self.at[0] and re.search(self.at[1], r.url.split("?")[0]):
            self.met += 1
            return route.fulfill(status=self.code, body="<html>Sign in</html>", headers={"content-type": "text/html"})
        if self.all:
            self.asked.append((r.method, r.url.split("?")[0]))
            return route.fulfill(status=self.code, body="<html>Sign in</html>", headers={"content-type": "text/html"})
        return route.continue_()


def ask(s, method, path, **kw):
    r = s.ctx.request.fetch(s.base + path, method=method, **kw)
    s.need(r.status < 300, f"{method} {path.split('?')[0]}", (r.status, r.text()[:200]))
    return r


def photos(s, res, case):
    stem = "c349-" + secrets.token_hex(4)
    with s.setup():
        folder = ask(s, "POST", f"/api/folders?name={stem}&path=ada").json()["path"]
        pic = ask(s, "POST", f"/api/files?folder={folder}&name={stem}.jpg&as_is=1", data=JPEG).json()["id"]
        ask(s, "POST", f"/api/photos/enable?folder={folder}")
        rows = lambda: ask(s, "GET", f"/api/photos?folder={folder}&sub=1").json().get("photos", [])  # noqa: E731
        s.need(s.wait_for(lambda: rows() and all(p["state"] != "pending" for p in rows()), 60, 1), "the picture is read")
        p = Page(s)
        s.open("drive")
        s.hook("home:photos", on=True)
        s.pg.wait_for_timeout(2000)
        s.hook("home:photos:folder", path=folder)  # the tab Photos would list every picture ada has
        state = lambda: s.snapshot("home.photos") or {}  # noqa: E731
        s.need(s.wait_for(lambda: state().get("count") == 1, 30), "the picture is listed", state().get("count"))
        s.hook("home:photos:open", index=0)
        s.need(s.wait_for(lambda: state().get("viewer"), 20), "the picture is open")
        s.pg.wait_for_timeout(2000)
    ed = lambda: state().get("photo_edit") or {}  # noqa: E731
    of = lambda what: ask(s, "GET", f"/api/photos/{what}/{pic}").json()  # noqa: E731
    if case == "info":
        with s.setup():
            if "viewer:info-panel" not in (s.snapshot("targets") or {}):
                s.click_text("viewer:info")
            s.need(s.wait_for(lambda: "viewer:info:field:title" in (s.snapshot("targets") or {}), 20), "the title box is there")
        before = of("info")
        toast = lambda: str((state().get("viewer") or {}).get("toast") or "")  # noqa: E731

        def save(word):
            s.click_text("viewer:info:field:title")
            s.pg.keyboard.press("Control+a")
            s.pg.keyboard.type(word, delay=40)
            s.pg.keyboard.press("Enter")
        p.at = ("PUT", r"/api/photos/info/")
        save("Pageword")
        res["the page answered"] = bool(s.wait_for(lambda: p.met, 15, 0.1))
        res["says that it isn't saved, and why"] = bool(s.wait_for(lambda: f"The details couldn't be saved: {FOREIGN}" in toast(), 8, 0.1))
        print("  told:", toast(), flush=True)
        s.shot("info-told")
        res["nothing on the server"] = of("info") == before
        p.at = None
        s.pg.wait_for_timeout(1500)
        save("Realword")
        res["then it is saved"] = bool(s.wait_for(lambda: "Realword" in json.dumps(of("info")), 20))
        return
    with s.setup():
        s.key("e", settle=2)
        s.need(s.wait_for(lambda: ed().get("open") is True and ed().get("loaded") and ed().get("writable") and ed().get("source"), 30), "the editor has the picture and its stored edits", ed())
        s.hook("home:photos:edit:slider", key="contrast", value=30)
        s.need(s.wait_for(lambda: ed().get("dirty") and (ed().get("edits") or {}).get("contrast") == 30, 10), "the change is there", ed())
    before = of("edits")

    def save():
        if case == "edits":
            return s.key("ctrl+s", settle=1)
        s.key("ctrl+shift+s", settle=1.5)
        s.click_text("Save copy")
    p.at = ("PUT", r"/api/photos/edits/") if case == "edits" else ("POST", r"/api/photos/export/")
    save()
    res["the page answered"] = bool(s.wait_for(lambda: p.met, 20, 0.2))
    want = ("Not saved: " if case == "edits" else "No copy made: ") + FOREIGN
    res["says that it isn't saved, and why"] = bool(s.wait_for(lambda: want in str(ed().get("error")), 8, 0.2))
    print("  told:", ed().get("error"), "/", ed().get("message"), flush=True)
    s.shot(f"{case}-told")
    res["the editor stays, with the change"] = ed().get("open") is True and (ed().get("edits") or {}).get("contrast") == 30 and "Saved" not in str(ed().get("message"))
    res["nothing on the server"] = of("edits") == before and len(rows()) == 1
    p.at = None
    save()
    if case == "edits":
        res["then it is saved"] = bool(s.wait_for(lambda: (of("edits").get("edits") or {}).get("contrast") == 30, 20))
    else:
        res["then there is a copy"] = bool(s.wait_for(lambda: len(rows()) == 2, 30)) and bool(s.wait_for(lambda: "Saved a copy" in str(ed().get("message")), 10))


def upload(s, res, _):
    stem, old, new = "c349-" + secrets.token_hex(4), b"the old words\n", b"the new words, picked from the disk\n"
    with s.setup():
        fid = ask(s, "POST", f"/api/files?folder=ada&name={stem}.txt&as_is=1", data=old).json()["id"]
        body = lambda: ask(s, "GET", f"/api/files/{fid}").body()  # noqa: E731
        p = Page(s)
        s.open("drive")
        s.pg.wait_for_timeout(2000)
        drive_search(s, stem)
        context_menu(s.pg, f"{stem}.txt", "Version history")
        s.need(s.wait_for(lambda: "history:upload" in (s.snapshot("targets") or {}), 20), "Version history is open")
        picked = Path(f"/tmp/{stem}.txt")
        picked.write_bytes(new)
    try:
        p.at = ("PUT", r"/api/files/[0-9a-f]+$")
        s.upload(str(picked), target="history:upload", expect_request=f"api/files/{fid}")
        res["the page answered"] = bool(s.wait_for(lambda: p.met, 10, 0.1))
        said = lambda: str(s.snapshot("home.error") or "")  # noqa: E731
        res["says that it isn't saved, and why"] = bool(s.wait_for(lambda: f"Not saved: {FOREIGN}" in said(), 10, 0.1))
        print("  told:", said(), flush=True)
        s.shot("upload-told")
        res["the file is the same"] = body() == old
        p.at = None
        s.upload(str(picked), target="history:upload", expect_request=f"api/files/{fid}")
        res["then it is saved"] = bool(s.wait_for(lambda: body() == new, 20))
    finally:
        picked.unlink()


def text_in(b):
    """The words in a .docx, .pptx or .csv."""
    if b[:2] != b"PK":
        return b.decode()
    z = zipfile.ZipFile(io.BytesIO(b))
    return " | ".join(html.unescape("".join(re.findall(r"<[aw]:t(?: [^>]*)?>([^<]*)<", z.read(n).decode()))) for n in sorted(z.namelist()) if re.fullmatch(r"word/document\.xml|ppt/slides/slide\d+\.xml", n))


def with_a_box(b):
    """A blank presentation has no text to type in: one box on its first slide, as in card417."""
    box = """<p:sp><p:nvSpPr><p:cNvPr id="99" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1219200" y="1371600"/>\
<a:ext cx="9753600" cy="702000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p>\
<a:pPr algn="ctr"/><a:r><a:rPr lang="en-GB" sz="4000"/><a:t>TITLE</a:t></a:r></a:p></p:txBody></p:sp></p:spTree>"""
    src, out = zipfile.ZipFile(io.BytesIO(b)), io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            d = src.read(i.filename)
            z.writestr(i, d.replace(b"</p:spTree>", box.encode()) if i.filename == "ppt/slides/slide1.xml" else d)
    return out.getvalue()


class File:
    """ada's file, open in its app."""

    def __init__(self, s, app, blocked=False):
        self.s, self.app, self.stem = s, app, "c349-" + secrets.token_hex(4)
        self.ext, address = {"docs": ("docx", "/docs/"), "slides": ("pptx", "/slides/"), "sheets": ("csv", "/")}[app]
        # Read by a session of her own: nothing answers in its place.
        self.me = s.pw.request.new_context()
        r = self.me.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers={"content-type": "application/json"})
        s.need(r.status == 200, "ada signed in", r.status)
        with s.setup():
            if app == "sheets":
                data = b"name;amount\r\nrent;1200\r\n"
            else:
                blank = ask(s, "POST", f"/api/new?kind={'doc' if app == 'docs' else 'slides'}&name=blank-{secrets.token_hex(4)}&folder=&token={self.stem}").json()["id"]
                data = self.get(f"/api/files/{blank}").body()
                data = with_a_box(data) if app == "slides" else data
            self.fid = ask(s, "POST", f"/api/files?folder=ada&name={self.stem}.{self.ext}&as_is=1", data=data).json()["id"]
            self.page = Page(s)
            s.pg.add_init_script(LINES + ("; window.__down = true" if blocked else ""))
            s.open("drive" if app == "sheets" else app, path=f"{address}?file={self.fid}&test")
            opened = {"docs": lambda: self.shell().get("page") == "live" and self.shell().get("title"), "slides": lambda: self.shell().get("serverName") and s.snapshot("shapeDump"),
                      "sheets": lambda: self.header().get("chip") and "Opening" not in self.header()["chip"]}[app]
            s.need(s.wait_for(opened, 60), "opened")
            s.pg.wait_for_timeout(2500)
            self.typing("ADAONE")
            s.need(s.wait_for(lambda: "ADAONE" in self.there() and self.saved(), 60), "the first words are saved", self.says())

    def get(self, path):
        r = self.me.get(self.s.base + path)
        if r.status != 200:
            self.s.need(False, path, r.status)
        return r

    def files(self, word=None):
        return [f["name"] for f in self.get("/api/files").json()["files"] if (word or self.stem) in f["name"]]

    def there(self):
        return text_in(self.get(f"/api/files/{self.fid}").body())

    def shell(self):
        return self.s.snapshot("shell") or {}

    def header(self):
        st = self.s.snapshot() or {}
        return st.get("header") or (st.get("shell") or {}).get("header") or {}

    def says(self):
        """What the page says of its saving."""
        if self.app == "sheets":
            return f"{self.header().get('chip')} ({' / '.join(self.header().get('more') or [])})"
        return str(self.shell().get("saved") or "")

    def saved(self):
        return self.says().startswith("Saved") if self.app == "sheets" else self.says() == "saved"

    def anywhere(self, words):
        """In what the page tells of itself, wherever it shows it."""
        return words in json.dumps(self.now(), ensure_ascii=False)

    def now(self):
        """All that the page tells of itself; nothing while it is being loaded again (Sheets after a restore)."""
        try:
            return self.s.snapshot() or {}
        except Exception as e:
            if "is not defined" not in str(e) and "context was destroyed" not in str(e):
                raise
            return {}

    def restored(self):
        """It says "Restored ... Undo"."""
        st = self.now()
        panel = st.get("history") or (st.get("shell") or {}).get("history") or {}
        return (json.loads(panel) if isinstance(panel, str) else panel).get("toast") is not None

    def typing(self, word):
        s = self.s
        s.pg.bring_to_front()
        if self.app == "docs":
            r = (self.shell().get("pageRects") or [[200, 150, 800, 400]])[0]
            s.click_xy(r[0] + r[2] / 2, r[1] + 120)
            s.pg.keyboard.press("Control+End")
        elif self.app == "slides":
            s.pg.mouse.dblclick(758, 282)
            s.pg.wait_for_timeout(500)
            s.pg.keyboard.press("Control+End")
        else:
            s.click_xy(300, 300)
        s.pg.keyboard.type(word, delay=25)
        if self.app != "docs":
            s.pg.keyboard.press("Escape" if self.app == "slides" else "Enter")


def every(s, res, case):
    blocked = case.endswith("blocked")
    app = "sheets" if blocked else re.sub("^(every|no)", "", case)
    f = File(s, app, blocked)
    p, says, saved, there = f.page, f.says, f.saved, f.there
    with s.setup():
        before = there()
        p.all, p.code = True, 403 if case.startswith("no") else 200
        lines = s.pg.evaluate("window.__away(true)")
        s.need(lines or app != "sheets", "there was a live line to cut", lines)
        start = time.monotonic()
        f.typing("ADATWO")
    puts = lambda: sum(m == "PUT" and a.endswith(f"/api/files/{f.fid}") for m, a in p.asked)  # noqa: E731
    # Until the first save is answered the page may still say "saved" of the words before.
    why = "Offline (Your changes are only in this tab" if case == "everysheets" else FOREIGN
    early, late, bar, told, first = [], [], False, False, None
    while time.monotonic() - start < LONG:
        s.pg.wait_for_timeout(500)
        now, at = says(), round(time.monotonic() - start, 1)
        if first is None and (puts() or told):
            first = at
        if saved():
            (early if first is None else late).append(at)
        bar |= bool(f.shell().get("offlineBar")) or "save:offline-bar" in (s.snapshot("targets") or {})
        if why in now and not told:
            told = True
            print(f"  told after {time.monotonic() - start:.0f} s:", now, flush=True)
            s.shot(f"{case}-told")
    roles = sum(a.endswith("/sharing") for _, a in p.asked)
    print(f"  called saved at {early} s, first answered or told at {first} s, called saved after that at {late} s", flush=True)
    print(f"  the page answered {len(p.asked)} requests: {puts()} saves, {roles} times what she may do", flush=True)
    s.need(roles or app == "sheets", "what she may do was asked meanwhile")
    if case != "everysheets":
        res["the page answered saves"] = puts() >= 2
    res["says that it isn't saved, and why"] = told
    res["never called saved after that, and soon"] = first is not None and first <= 15 and not late
    if app == "docs":
        res["not Offline as well"] = not bar
    s.need(there() == before, "nothing on the server meanwhile")
    p.all = False
    s.pg.evaluate("window.__away(false)")
    print("  the server answers again; the page says:", says(), flush=True)
    res["then saved without a click"] = bool(s.wait_for(lambda: "ADATWO" in there() and saved(), 90, 1))
    print("  then:", says(), flush=True)
    s.shot(f"{case}-back")
    f.typing("ADATHREE")
    res["what she types next is saved too"] = bool(s.wait_for(lambda: "ADATHREE" in there() and saved(), 60, 1))
    res["one file"] = f.files() == [f"{f.stem}.{f.ext}"]


def copyto(s, res, _):
    f = File(s, "sheets")
    p, new = f.page, f"Copy of {f.stem}"
    told = lambda: str(s.snapshot("copyTo") or "")  # noqa: E731

    def copy():
        tab = next(t for t in (s.snapshot("targets") or {}) if t.startswith("tab:menu:"))
        s.click_text(tab)
        s.click_text("Copy to")
        s.click_text("New spreadsheet")
    with s.setup():
        s.need(f.files(new) == [], "no copy yet")
    p.at = ("POST", r"/api/files$")
    copy()
    res["the page answered"] = bool(s.wait_for(lambda: p.met, 15, 0.1))
    res["says that it isn't copied, and why"] = bool(s.wait_for(lambda: f"The sheet wasn't copied: {FOREIGN}" in told(), 8, 0.1))
    print("  told:", told(), flush=True)
    s.shot("copyto-told")
    res["never called copied"] = "was copied" not in told()
    s.need(f.files(new) == [], "nothing on the server")
    p.at = None
    s.click_text("Close")
    s.need(s.wait_for(lambda: not told(), 10), "the message is closed")
    copy()
    res["then there is a copy"] = bool(s.wait_for(lambda: len(f.files(new)) == 1, 20))
    res["and it says so"] = bool(s.wait_for(lambda: "was copied to a new spreadsheet" in told(), 10))


def restore(s, res, case):
    f = File(s, case[7:])
    p = f.page
    done = f.restored

    def older():
        s.click_text("save-icon")
        rows = lambda: sorted((t for t in (s.snapshot("targets") or {}) if re.fullmatch(r"history:row-[1-9]\d*", t)), key=lambda t: int(t[12:]))  # noqa: E731
        s.need(s.wait_for(rows, 20, 0.2), "an older version in the panel")
        kept = [v["v"] for v in f.get(f"/api/files/{f.fid}/history").json()["versions"]]
        want = f"history:row-{kept.index(first) + 1}"
        s.need(want in rows(), "the version with the first words is there", (want, rows()))
        s.click_text(want)
        s.need(s.wait_for(lambda: "history:restore" in (s.snapshot("targets") or {}), 20), "Restore is there")
        s.pg.wait_for_timeout(1500)
    with s.setup():
        s.pg.wait_for_timeout(3000)
        f.typing("ADATWO")
        s.need(s.wait_for(lambda: "ADATWO" in f.there() and f.saved(), 60), "the second words are saved", f.says())
        old = lambda v: text_in(f.get(f"/api/files/{f.fid}/versions/{v}").body())  # noqa: E731
        first = next((v["v"] for v in f.get(f"/api/files/{f.fid}/history").json()["versions"] if "ADAONE" in old(v["v"]) and "ADATWO" not in old(v["v"])), None)
        s.need(first is not None, "a version with only the first words")
        newest = f.there()
        older()
    s.need(not done(), "nothing said of a restore yet")
    # Sheets reads the page again after a restore, without `&test`: put it back, or the page tells nothing.
    s.pg.route(re.compile(r"\?file=[^&]*$"), lambda r: r.fulfill(status=302, headers={"location": r.request.url + "&test"}) if r.request.resource_type == "document" else r.fallback())
    p.at = ("POST", r"/restore$")
    s.click_text("history:restore")
    res["the page answered"] = bool(s.wait_for(lambda: p.met, 15, 0.1))
    res["says that it isn't restored, and why"] = bool(s.wait_for(lambda: f.anywhere(FOREIGN), 10, 0.1))
    res["never called restored"] = not s.wait_for(done, 5, 0.1)
    print("  told:", f.anywhere(FOREIGN), "; called restored:", done(), flush=True)
    s.shot(f"{case}-told")
    s.need(f.there() == newest, "nothing on the server")
    p.at = None
    if "history:close" in (f.now().get("targets") or {}):
        s.click_text("history:close")
        s.pg.wait_for_timeout(1500)
    f.typing("ADATHREE")
    res["what she types next is saved, with the words before"] = bool(s.wait_for(lambda: "ADATHREE" in f.there() and (f.app == "sheets" or "ADATWO" in f.there()) and f.saved(), 60, 1))
    res["one file"] = f.files() == [f"{f.stem}.{f.ext}"]
    latest = f.there()
    older()
    s.click_text("history:restore")
    res["then it is restored"] = bool(s.wait_for(lambda: "ADAONE" in f.there() and "ADATWO" not in f.there() and "ADATHREE" not in f.there(), 30))
    res["and it says so"] = bool(s.wait_for(done, 15))
    if f.app != "sheets":
        return
    s.need(f.there() != latest, "the older version is what the server has")
    s.click_text("history:undo")
    res["Undo puts the newest words back"] = bool(s.wait_for(lambda: f.there() == latest, 30))
    res["and takes its message away"] = bool(s.wait_for(lambda: f.now() and f.saved() and not done(), 30, 0.5))
    f.typing("ADAFOUR")
    res["what she types after Undo is saved"] = bool(s.wait_for(lambda: "ADAFOUR" in f.there() and f.saved(), 60, 1))
    s.shot(f"{case}-undone")


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots") as s:
                with s.setup():
                    s.sign_in("ada")
                (upload if case == "upload" else copyto if case == "copyto" else restore if case.startswith("restore") else every if case.startswith(("every", "no")) else photos)(s, res, case)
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
