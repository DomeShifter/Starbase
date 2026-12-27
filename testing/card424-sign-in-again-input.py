#!/usr/bin/env python3
"""Card 424: a sign-in ends while someone types. What is typed is never saved as somebody else and never lost.

Per app (Docs, Slides, Sheets, Kanban, Notes), in SBK_BROWSER (chromium or firefox):
 other  Anna's sign-in ends, she types on; Ben, who MAY edit the file, signs in on the same browser (another tab):
        nothing is saved for 25 s, the page says whose it is, closing would ask. Anna signs in again there: saved once.
 box    (Sheets, Kanban, Notes: the shared sign-in box) the box says what isn't saved is kept; Ben signs in IN THE BOX: it stays
        and says whose text it is, nothing saved; Anna signs in in the box: it closes, no "leave page?", the page is the
        same one (not loaded again), saved once.
 view, none  as other, but Ben may only view the file, or has no access to it: his role is never taken for Anna's, so once
        she is back what she typed is saved, and what she types next too.
 idle   Nothing unsaved: Ben signs in in another tab, then stars a file in Anna's still open Drive. Not starred for
        her; the page starts again as Ben by itself, without a question.
 bin    Both have a file of the same name in their Bin. Anna's Bin is open; Ben signs in in another tab; "Delete forever"
        and "Empty bin" on Anna's page: both Bins keep their file, and the page starts again as Ben.
 undo   Sheets, nobody signs out: Ben changes Anna's cell, her undo is refused: "Can't undo" stays on the page and the
        page is the same one.
 song   Drive: a song whose tags can't be read (a real 422 of the server) plays on; the page is the same one.
 close  Notes: closing the tab with the refused save asks first.
The end = that session removed on the server and its cookie dropped. Every "not saved" uses the reader that saw the
first typing and later sees the second. Args: [APPS comma [SCENARIOS comma]].  Run by starbase-browser-kit."""
import io, json, os, secrets, struct, sys, time, urllib.error, urllib.request, zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, context_menu, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
J = {"content-type": "application/json"}
# The ship step adds "--browser chromium" (SBK_BROWSER says the same): options and their values are not apps.
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
APPS = (ARGS[0] if ARGS else "docs,slides,sheets,kanban,notes,drive").split(",")
SCEN = (ARGS[1] if len(ARGS) > 1 else "other,view,none,box,idle,bin,close,undo,song").split(",")
BOX = ("sheets", "kanban", "notes")
res = []


class Api:
    """A person's own sign-in outside the browser."""

    def __init__(self, base, user=None, pw=None, cookie=""):
        self.base, self.cookie = base, cookie
        if user:
            r, h, _ = self.call("POST", "/api/login", {"username": user, "password": pw})
            assert r == 200, (user, r)
            self.cookie = "; ".join(v.split(";")[0] for k, v in h if k.lower() == "set-cookie" and "=;" not in v)

    def call(self, m, path, body=None, headers=None):
        rq = urllib.request.Request(self.base + path, method=m, data=None if body is None else json.dumps(body).encode(),
                                    headers={**J, "Cookie": self.cookie, "Origin": self.base, **(headers or {})})
        try:
            with urllib.request.urlopen(rq, timeout=30) as r:
                return r.status, r.getheaders(), r.read()
        except urllib.error.HTTPError as e:
            return e.code, list(e.headers.items()), e.read()

    def ok(self, m, path, body=None, headers=None):
        r = self.call(m, path, body, headers)
        assert r[0] in (200, 201), (m, path, r[0], r[2][:200])
        return r[2]


def words_in(b):
    """The text of a file: the parts of a zip (docx, pptx, xlsx) or the bytes."""
    try:
        z = zipfile.ZipFile(io.BytesIO(b))
        return "\n".join(z.read(n).decode("utf8", "replace") for n in z.namelist() if n.endswith((".xml", ".json")))
    except zipfile.BadZipFile:
        return b.decode("utf8", "replace")


def cells_with(b, w):
    """How many cells of an .xlsx hold exactly `w` (a repeated text is stored once, so its count in the file says nothing)."""
    z, ns, n = zipfile.ZipFile(io.BytesIO(b)), "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}", 0
    text = lambda e: "".join(t.text or "" for t in e.iter(ns + "t"))
    shared = [text(e) for e in ET.fromstring(z.read("xl/sharedStrings.xml")).iter(ns + "si")] if "xl/sharedStrings.xml" in z.namelist() else []
    for name in z.namelist():
        if name.startswith("xl/worksheets/sheet"):
            for c in ET.fromstring(z.read(name)).iter(ns + "c"):
                v = c.find(ns + "v")
                got = shared[int(v.text)] if c.get("t") == "s" else text(c) if c.get("t") == "inlineStr" else (v.text if v is not None else "")
                n += got == w
    return n


def idle(scen, all_of_it=False):
    """The second person on the first one's open Drive tab, nothing unsaved."""
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        br = os.environ.get("SBK_BROWSER") or "chromium"

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{br}] drive {scen}: {what}", "" if ok else str(d)[:400], flush=True)

        with s.setup():
            ada, who = Api(s.base, "ada", "adapassword"), []
            for tag in ("anna", "ben"):
                u, p = tag + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
                ada.ok("POST", "/api/users", {"username": u, "name": u.capitalize(), "password": p})
                who.append((u, p, Api(s.base, u, p)))
            (au, ap, A), (bu, bp, B) = who
            asked = []
            s.pg.on("dialog", lambda d: (asked.append(d.type), d.accept()))
            if scen == "bin":
                name = "same" + secrets.token_hex(3)
                for x in (A, B):
                    f = json.loads(x.ok("POST", f"/api/new?kind=doc&name={name}&folder=&token=t{secrets.token_hex(6)}"))
                    x.ok("DELETE", f"/api/files/{f['id']}")
            file = "c424" + secrets.token_hex(3)
            A.ok("POST", f"/api/new?kind=doc&name={file}&folder=&token=t{secrets.token_hex(6)}")
            s.sign_in(au, ap)
            s.open("drive", tab="bin" if scen == "bin" else None)
        if scen == "bin":
            held = lambda x: name in x.ok("GET", "/api/bin").decode()
            button = "Empty bin" if all_of_it else f"bin:purge:{name}.docx"
            with s.setup():
                s.need_text(button)
                assert s.snapshot("account.user.username") == au and held(A) and held(B), "both Bins hold the file"
                assert s.ctx.request.post(s.base + "/api/login", data=json.dumps({"username": bu, "password": bp}), headers=J).status == 200
                s.click_text(button)
                s.need_text("bin_purge:ok")
            s.click_text("bin_purge:ok")
            what = "Empty bin" if all_of_it else "Delete forever"
            rec(f"{what}: the page starts again as Ben by itself", s.wait_for(lambda: s.snapshot("account.user.username") == bu, 40), s.snapshot("account"))
            rec(f"{what}: both Bins keep their file", held(A) and held(B), (held(A), held(B)))
            # The reader sees a file go: Anna empties her own Bin.
            A.ok("DELETE", "/api/bin")
            rec("control: Anna's own Empty bin takes hers only", not held(A) and held(B))
            s.shot(f"{br}-drive-bin")
            return
        with s.setup():
            s.need_text(f"item:{file}.docx")
            s.pg.evaluate("window.__same = 1")
            assert s.snapshot("account.user.username") == au
            assert s.ctx.request.post(s.base + "/api/login", data=json.dumps({"username": bu, "password": bp}), headers=J).status == 200
            time.sleep(3)
            assert s.pg.evaluate("window.__same") == 1, "the page waits until Ben does something"
            starred = lambda: next(f for f in json.loads(A.ok("GET", "/api/files"))["files"] if f["name"].startswith(file)).get("starred")
            assert not starred()
            menu(s, f"{file}.docx")
        rec("the page starts again as Ben by itself", s.wait_for(lambda: s.snapshot("account.user.username") == bu, 40), s.snapshot("account"))
        rec("it was loaded again, nothing asked", not s.pg.evaluate("window.__same") and not asked, asked)
        rec("Anna's file is as it was", not starred())
        s.shot(f"{br}-drive-idle")


def two(br, app, scen):
    """A session, its reporter and Anna and Ben (new accounts)."""
    s = Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light")

    def rec(what, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + f"[{br}] {app} {scen}: {what}", "" if ok else str(d)[:400], flush=True)

    ada, who = Api(s.base, "ada", "adapassword"), []
    for tag in ("anna", "ben"):
        u, p = tag + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
        ada.ok("POST", "/api/users", {"username": u, "name": u.capitalize(), "password": p})
        who.append((u, p, Api(s.base, u, p)))
    return s, rec, who


def undo():
    """Two people in one sheet, a refused undo: Anna can read the message, on the page she had."""
    br = os.environ.get("SBK_BROWSER") or "chromium"
    s, rec, ((au, ap, A), (bu, bp, _)) = two(br, "sheets", "undo")
    with s:
        with s.setup():
            fid = json.loads(A.ok("POST", f"/api/new?kind=sheet&name=c424-undo-{secrets.token_hex(3)}&folder=&token=t{secrets.token_hex(6)}"))["id"]
            A.ok("POST", f"/api/files/{fid}/sharing", {"people": {bu: "edit"}})
            has = lambda w: cells_with(A.ok("GET", f"/api/files/{fid}"), w) == 1
            s.sign_in(au, ap)
            s.pg.add_init_script("(() => { const W = window.WebSocket; window.__got = []; window.WebSocket = class extends W { constructor(...a) { super(...a); this.addEventListener('message', m => { if (typeof m.data === 'string' && m.data.includes('t undo: someone has changed')) window.__got.push(m.data); }); } }; })()")

            def cell(w):
                s.wait_for(lambda: s.snapshot("live") and s.snapshot("saveStatus") == "Saved", 30)
                s.click_xy(400, 330)
                s.pg.keyboard.type(w, delay=40)
                s.pg.keyboard.press("Enter")
                assert s.wait_for(lambda: has(w), 40), f"{w} is on the server"

            s.open("sheets", path=f"/?file={fid}&test")
            cell("anna1")
            anna, ctx = s.pg, s.b.new_context(viewport={"width": 1280, "height": 800})
            assert ctx.request.post(s.base + "/api/login", data=json.dumps({"username": bu, "password": bp}), headers=J).status == 200
            s.pg = ctx.new_page()
            s.open("sheets", path=f"/?file={fid}&test")
            cell("ben2")
            ctx.close()
            s.pg = anna
            anna.bring_to_front()
            s.click_xy(400, 330)
            assert s.wait_for(lambda: dig(s.snapshot("cell"), "input") == "ben2", 20), s.snapshot("cell")
            anna.evaluate("window.__same = 1")
            shown = lambda: "Close" in (s.snapshot("targets") or {})
            assert not shown(), "no message before"
            anna.keyboard.press("Control+z")
        rec("the server refuses the undo", s.wait_for(lambda: anna.evaluate("(window.__got || []).length"), 20))
        rec("the message shows", s.wait_for(shown, 10), list(s.snapshot("targets") or {})[:40])
        anna.wait_for_timeout(12000)
        rec("it stays, on the same page", anna.evaluate("window.__same") == 1 and shown(), anna.evaluate("window.__same"))
        s.shot(f"{br}-sheets-undo")
        rec("Ben's text is still there", has("ben2"))


def song():
    """The server can't read this file's tags: the bar keeps playing, or stays open where there is no sound output."""
    br = os.environ.get("SBK_BROWSER") or "chromium"
    s, rec, ((au, ap, A), _) = two(br, "drive", "song")
    with s:
        with s.setup():
            # 40 s of silence as a .wav; the tags of a damaged one are what the server refuses.
            data = b"\0\0" * 8000 * 40
            wav = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, 8000, 16000, 2, 16) + b"data" + struct.pack("<I", len(data)) + data
            s.sign_in(au, ap)
            ids, name = [], "c424" + secrets.token_hex(3)
            for n, b in ((name, wav), (name + "bad", b"not a sound")):
                r = s.pg.request.post(f"{s.base}/api/files?name={n}.wav&as_is=1", data=b)
                assert r.status in (200, 201), r.status
                ids.append(r.json()["id"])
            code, _, body = A.call("GET", f"/api/files/{ids[1]}/tags")
            assert code == 422 and b"other_person" not in body, (code, body)
            asked = []
            s.ctx.route(f"**/api/files/{ids[0]}/tags", lambda r: (asked.append(1), r.fulfill(status=code, body=body, content_type="application/json")))
            s.open("drive")
            s.need_text(f"item:{name}.wav")
            s.pg.evaluate("window.__same = 1")
            s.double_click_text(f"item:{name}.wav")
            assert s.wait_for(lambda: s.snapshot("home.musicBar") is not None, 20), "no music bar"
            assert s.wait_for(lambda: asked, 20), "the page asked for the tags"
        s.pg.wait_for_timeout(8000)
        bar = s.snapshot("home.musicBar") or {}
        rec("the page is the same one and the bar is open", s.pg.evaluate("window.__same") == 1 and bar.get("element"), bar)
        if br == "firefox":
            print("NOTE firefox: no sound output here, playing not judged", bar.get("playing"), bar.get("pos"), flush=True)
        else:
            rec("it plays on", bar.get("playing") and (bar.get("pos") or 0) > 3, bar)
        s.shot(f"{br}-drive-song")


def menu(s, name):
    """Anna's file > Star: a write, refused for Ben."""
    context_menu(s, name, "Star")


def run(app, scen):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        br = os.environ.get("SBK_BROWSER") or "chromium"

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{br}] {app} {scen}: {what}", "" if ok else str(d)[:400], flush=True)

        with s.setup():
            ada = Api(s.base, "ada", "adapassword")

            def person(tag):
                u, p = tag + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
                ada.ok("POST", "/api/users", {"username": u, "name": u.capitalize(), "password": p})
                return u, p, Api(s.base, u, p)

            (au, ap, A), (bu, bp, B) = person("anna"), person("ben")
            kind = {"docs": "doc", "slides": "slides", "kanban": "board", "notes": "notes", "sheets": "sheet"}[app]
            fid = json.loads(A.ok("POST", f"/api/new?kind={kind}&name=c424-{app}-{secrets.token_hex(3)}&folder=&token=t{secrets.token_hex(6)}"))["id"]
            root = f"/api/{'notes' if app == 'notes' else 'files'}/{fid}"

            def read():
                return words_in(A.ok("GET", root))

            if scen != "none":
                may = "view" if scen == "view" else "edit"
                A.ok(*(("PUT", root + "/share") if app == "notes" else ("POST", root + "/sharing")), {"people": {bu: may}})
            assert (B.call("GET", root)[0] == 200) == (scen != "none"), "what Ben may open"
            if app == "kanban":
                v = json.loads(A.ok("GET", root))
                row = next(f for f in json.loads(A.ok("GET", "/api/files"))["files"] if f["id"] == fid)
                v["columns"][0]["cards"] = [{"title": "Card one", "number": None, "description": "start", "label": "", "due": "", "checklist": []}]
                A.ok("PUT", root, v, {"If-Match": row["version"]})
            s.sign_in(au, ap)
            pg, asked = s.pg, []

            def on_dialog(d):
                asked.append(d.type)
                d.accept()

            pg.on("dialog", on_dialog)
            pg.add_init_script("(() => { const W = window.WebSocket; window.__ws = []; window.WebSocket = class extends W { constructor(...a) { super(...a); window.__ws.push(this); } }; })()")
            path = {"docs": f"/docs/?file={fid}&test", "slides": f"/slides/?file={fid}&test", "kanban": f"/?test=&board={fid}", "notes": f"/?test=&notes={fid}", "sheets": f"/?file={fid}&test"}[app]
            w1 = w2 = ""

            def note():
                s.click_text("notes:card:0")
                s.need_text("notes:note-title")
                s.click_text("notes:note-title")
                pg.keyboard.press("End")

            def put(w):
                pg.keyboard.type(" " + w if app != "sheets" else w, delay=40)
                if app == "sheets":
                    pg.keyboard.press("Enter")
                if app == "notes":
                    s.click_text("notes:note-done")

            def start(first):
                """Open the file and put the cursor where the typing goes. Again (first=False): the notebook is already there."""
                nonlocal w1, w2
                w1, w2 = "aa" + secrets.token_hex(4), "zz" + secrets.token_hex(4)
                s.open("sheets" if app == "sheets" else "drive", path=path)
                time.sleep(4)
                if app == "docs":
                    q = (s.snapshot("pageRects") or [[200, 150, 800, 400]])[0]
                    s.click_xy(q[0] + q[2] / 2, q[1] + 120)
                elif app == "slides":
                    i = s.hook("insert.textBox", rect=[100, 60, 500, 60])
                    s.hook("text.edit", id=i.get("id"))
                    time.sleep(.8)
                elif app == "sheets":
                    s.wait_for(lambda: s.snapshot("live") and s.snapshot("saveStatus") == "Saved", 30)
                    s.click_xy(400, 330)
                elif app == "kanban":
                    s.need_text("kanban:card:0:0")
                    s.click_text("kanban:expand:0:0")
                    s.need_text("kanban:card-description")
                    s.click_text("kanban:card-description")
                    pg.keyboard.press("Control+End")
                else:
                    if first:
                        s.need_text("notes:new-text")
                        s.click_text("notes:new-text")
                        pg.keyboard.type("first")
                        s.click_text("notes:new-title")
                        pg.keyboard.type("Note")
                        s.click_text("notes:add")
                        time.sleep(3)
                    note()

            def end_it():
                """Type w1, then end this one session: on the server and its cookie."""
                put(w1)
                assert s.wait_for(lambda: w1 in read(), 40), "typing before the end is on the server"
                time.sleep(3)
                pg.evaluate("window.__same = 1")
                ck = [c for c in s.ctx.cookies() if "session" in c["name"] and c["value"]]
                assert len(ck) == 1, [c["name"] for c in ck]
                page = Api(s.base, cookie=f"{ck[0]['name']}={ck[0]['value']}")
                page.call("POST", "/api/logout", {})
                assert page.call("GET", "/api/users")[0] == 401
                s.ctx.clear_cookies()
                if app == "sheets":
                    # The server itself ends the live connection with the sign-in; nobody cuts it here.
                    assert pg.evaluate("window.__ws.length"), "a live connection was open"
                    gone = s.wait_for(lambda: pg.evaluate("window.__ws.every(w => w.readyState === 3)"), 10)
                    rec("the live connection ends with the sign-in", bool(gone), pg.evaluate("window.__ws.map(w => w.readyState)"))
                if app == "notes":
                    note()

            start(True)
            end_it()

        def arm():
            """Right before the first letter: is the sign-in box open? Looked at in the page itself, at the first key event
            (and when armed), so there is no gap between looking and the first letter. Also times: when the box opened, first and last key."""
            pg.evaluate("""(() => {
                const open = () => { const e = document.getElementById('ss_signin_back'); return !!e && getComputedStyle(e).display !== 'none'; };
                const T = window.__tr = {openAtArm: open(), openAtKey: null, keyAt: null, lastKey: null, openedAt: null};
                if (T.openAtArm) T.openedAt = performance.now();
                if (window.__trOn) return;
                window.__trOn = true;
                addEventListener('keydown', () => { const t = window.__tr, n = performance.now(); if (t.keyAt === null) { t.keyAt = n; t.openAtKey = open(); } t.lastKey = n; }, true);
                new MutationObserver(() => { const t = window.__tr; if (t.openedAt === null && open()) t.openedAt = performance.now(); })
                    .observe(document.documentElement, {subtree: true, childList: true, attributes: true});
            })()""")

        # A box that opens WHILE somebody types is what is tested. A box that was open before the first letter is a wrong
        # set-up (not a fault of the app): sign in, type and end the session again, up to 3 times, then INVALID (exit 3).
        for attempt in range(1, 4 if app in BOX else 2):
            if app in BOX:
                arm()
            put(w2)
            if app not in BOX:
                break
            tr = pg.evaluate("window.__tr")
            if not (tr["openAtArm"] or tr["openAtKey"]):
                print(f"  box opened {'after the typing' if tr['openedAt'] is None else str(round(tr['openedAt'] - tr['keyAt'])) + ' ms after the first letter'} (typing took {round(tr['lastKey'] - tr['keyAt'])} ms)", flush=True)
                break
            print(f"  [{br}] {app} {scen}: the sign-in box was already open before the first letter (try {attempt} of 3)", flush=True)
            if attempt == 3:
                print(f"INVALID: [{br}] {app} {scen}: on all 3 tries the sign-in box was already open before the first letter, so the case could not be set up. Nothing was proved.", flush=True)
                sys.exit(3)
            with s.setup("set the case up again"):
                asked.clear()
                s.ctx.clear_cookies()
                s.sign_in(au, ap)
                start(False)
                end_it()
        if app in BOX:
            time.sleep(1)
            stolen = pg.evaluate("document.getElementById('ss_username').value")
            rec("the sign-in box took none of the typing", stolen == "", (stolen, w2, s.snapshot("editing")))

        def said():
            """What the page says about saving (the app's own state)."""
            x = s.snapshot() or {}
            here = {"docs": x.get("shell"), "slides": x.get("shell"), "kanban": dig(x, "home", "kanban"), "notes": dig(x, "home", "notes")}.get(app, x)
            return json.dumps(here if app != "kanban" else (here or {}).get("error"), ensure_ascii=False)

        def box():
            return pg.evaluate("(() => { const e = document.getElementById('ss_signin_back'); return e && getComputedStyle(e).display !== 'none' ? e.innerText.replace(/\\s+/g, ' ') : ''; })()")

        def tab(u, p):
            assert s.ctx.request.post(s.base + "/api/login", data=json.dumps({"username": u, "password": p}), headers=J).status == 200

        def in_box(u, p):
            pg.fill("#ss_username", u)
            pg.fill("#ss_password", p)
            pg.click("#ss_signin_go")

        def saved_as_anna():
            rec("Anna is back: saved by itself", s.wait_for(lambda: w2 in read(), 45), said())
            time.sleep(6)
            n = cells_with(A.ok("GET", root), w2) if app == "sheets" else read().count(w2)
            rec("saved once", n == 1, n)
            if app != "notes":  # notebooks keep no versions by person
                h = json.loads(A.ok("GET", f"/api/files/{fid}/history"))
                by = [v.get("author") for v in [h["current"], *h["versions"]]]
                rec("the versions name Anna, none names Ben", au in by and bu not in by, by)
            rec("no new file for Ben", not [f for f in json.loads(B.ok("GET", "/api/files"))["files"] if "conflict" in f["name"]])

        whose = f"This page belongs to {au.capitalize()}"
        if scen in ("other", "view", "none"):
            time.sleep(4)
            tab(bu, bp)
            time.sleep(25)  # two role checks (10 s) and a few tries again
            rec("not saved as Ben", w2 not in read())
            rec("says whose page it is", whose in said() + box() + json.dumps(s.snapshot() or {}, ensure_ascii=False), said() + box())
            s.shot(f"{br}-{app}-{scen}")
            tab(au, ap)
            saved_as_anna()
            rec("no sign-in box left", s.wait_for(lambda: not box(), 15), box())
            if app in ("docs", "slides"):
                w3 = "yy" + secrets.token_hex(4)
                put(w3)
                rec("the page can still be typed in, and saves", s.wait_for(lambda: w3 in read(), 40), said())
        elif scen == "box":
            rec("the box shows and says the text is kept", s.wait_for(lambda: "saved on this page is kept" in box(), 70), box() + said())
            in_box(bu, bp)
            rec("Ben in the box: it says whose text it is", s.wait_for(lambda: whose in box(), 20), box())
            time.sleep(10)
            rec("not saved as Ben", w2 not in read())
            s.shot(f"{br}-{app}-box")
            in_box(au, ap)
            rec("Anna in the box: it closes", s.wait_for(lambda: not box(), 20), box())
            saved_as_anna()
            rec("the page was not loaded again, and nothing asked", pg.evaluate("window.__same") == 1 and not asked, asked)
        else:
            time.sleep(4)
            h = s.ctx.new_page()
            pg.close(run_before_unload=True)
            h.wait_for_timeout(5000)
            rec("closing asks first", "beforeunload" in asked, asked)


for a in APPS:
    for c in SCEN:
        if (c in ("idle", "bin", "song")) != (a == "drive") or (c == "undo" and a != "sheets") or (c == "box" and a not in BOX) or (c == "close" and a != "notes") or (c == "view" and a not in ("docs", "slides")):
            continue
        if c in ("undo", "song"):
            {"undo": undo, "song": song}[c]()
            Session._open = False
            continue
        if a == "drive":
            idle(c)
            if c == "bin":  # a page of its own each: one browser holding three Drives runs out of memory
                Session._open = False
                idle(c, all_of_it=True)
            Session._open = False
            continue
        run(a, c)
        Session._open = False
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
