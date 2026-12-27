#!/usr/bin/env python3
"""Card 419: somebody types without a break in Docs, Slides, Notes or Kanban (real keyboard) while the server restarts. Afterwards the
FILE ON THE SERVER holds everything typed, once and in order; there is no "(conflicted copy)"; the page says "saved" with no
message left, by itself and without a reload.
The browser can't restart the server: whoever runs this restarts the test container (`docker restart -t 10`, as a release does)
each time a line "RESTART NOW <n>" is printed. The page reaches the server through a small relay in this script, so that the
restart comes at a chosen moment of a real connection. The rounds:
  typing   a change is on the page, no save on its way            sending  half of a save has reached the server
  answer   the save is stored, its answer never reaches the page  sent     at once when a save starts, nothing held
  quiet    all was saved, then the restart, then typing goes on
More cases: `delete` (Notes: a note is deleted while the save before it has no answer yet), `undo` (that, and Undo at once), `picture` (Docs: a picture of 5 MB is inserted, the restart comes when half of that save is sent) and `close` (each app:
the tab is closed 3 seconds after the server went away; WANTED: the browser asked first, or the words are there or offered when
it is opened again).
Notes saves a note when it is added, so there each round adds notes one after another.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card419-restart-all-apps-input.py
     [apps=docs,slides,notes,kanban] [cases=typing,...] [lose]
`lose` is the check of the check: from the moment of the restart on no save gets through any more, and every case must say FAIL.
Exit 1 on any FAIL, 3 when the test itself is broken (no restart seen, the moment was missed)."""
import base64, html, io, json, os, re, secrets, socket, struct, sys, threading, time, traceback, urllib.request, zipfile, zlib

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, SetupError  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
J = {"content-type": "application/json"}
ARGS = dict(a.split("=", 1) for a in sys.argv[1:] if "=" in a)
LOSE = "lose" in sys.argv[1:]
BR = os.environ.get("SBK_BROWSER") or "chromium"
MOMENTS = ["typing", "sending", "answer", "sent", "quiet"]
SETTLE = 20 if LOSE else 75


class Relay:
    """Passes the page's connections on to the server, byte for byte. `arm` picks what the next save (PUT) meets."""

    def __init__(self, target):
        self.target, self.mode, self.n, self.block = target, None, 0, False
        self.caught, self.stored, self.log, self.t0 = threading.Event(), False, [], time.time()
        self.ls = socket.create_server(("0.0.0.0", 0), backlog=64)
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as k:
            k.connect(("10.255.255.255", 1))  # sends nothing: the machine's own address, plain http as in a house
            self.base = f"http://{k.getsockname()[0]}:{self.ls.getsockname()[1]}"
        self.downs, self.up, self.boot = 0, True, None
        threading.Thread(target=self.accept, daemon=True).start()
        threading.Thread(target=self.watch, daemon=True).start()

    def note(self, *what): self.log.append((round(time.time() - self.t0, 2), *what))

    def watch(self):
        """Sees the server go away and come back."""
        while True:
            try: up = urllib.request.urlopen(f"http://{self.target[0]}:{self.target[1]}/api/info", timeout=2).status < 500
            except urllib.error.HTTPError as e: up = e.code < 500
            except Exception: up = False
            if up != self.up:
                self.up = up; self.note("server", "up" if up else "down")
                if not up: self.downs += 1
            time.sleep(0.05)

    def arm(self, mode, least=0): self.caught.clear(); self.stored = False; self.least = least; self.mode = mode

    def restart(self):
        self.n += 1; self.note("asked for restart", self.n); self.block = True; print(f"RESTART NOW {self.n}", flush=True); self.caught.set()

    def accept(self):
        while True:
            c, _ = self.ls.accept()
            threading.Thread(target=self.serve, args=(c,), daemon=True).start()

    def serve(self, c):
        try: up = socket.create_connection(self.target, timeout=5)
        except OSError: c.close(); return
        up.settimeout(None); st = {"drop": False}

        def back():
            try:
                while (d := up.recv(65536)):
                    if st["drop"]:
                        if not self.stored:
                            self.stored = d.split(b"\r\n", 1)[0].split(b" ")[1] == b"200"; self.note("answer held", d[:30]); self.restart()
                        continue
                    c.sendall(d)
            except OSError: pass
            close()

        def close():
            for x in (c, up):
                try: x.shutdown(socket.SHUT_RDWR)
                except OSError: pass

        threading.Thread(target=back, daemon=True).start()
        try:
            while (d := c.recv(65536)):
                if d.startswith(b"PUT ") and (b"/api/files/" in d[:200] or b"/api/notes/" in d[:200]) and b"/thumb" not in d[:200]:
                    if self.block and LOSE: self.note("save", "blocked"); break
                    while b"\r\n\r\n" not in d: d += c.recv(65536)
                    size = int(re.search(rb"(?i)content-length: *(\d+)", d.split(b"\r\n\r\n", 1)[0])[1]); mode = None
                    if self.mode and size >= self.least: mode, self.mode = self.mode, None
                    self.note("save", mode or "", size)
                    if mode in ("sending", "answer", "sent"):
                        head, body = d.split(b"\r\n\r\n", 1)
                        if mode == "answer": st["drop"] = True
                        if mode == "sending":
                            while len(body) < size // 2: body += c.recv(65536)
                            up.sendall(head + b"\r\n\r\n" + body[:size // 2])
                            self.note("half sent", size // 2, size); self.restart()
                            while up.fileno() >= 0 and self.up: time.sleep(0.05)  # the rest never comes before the server is gone
                            break
                        up.sendall(d)
                        if mode == "sent": self.restart()
                        continue
                up.sendall(d)
        except OSError: pass
        close()


def picture(n):
    raw = b"".join(b"\0" + os.urandom(n * 3) for _ in range(n))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))  # noqa: E731
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 1)) + chunk(b"IEND", b"")


def text_of(data, part, tag):
    z = zipfile.ZipFile(io.BytesIO(data))
    names = sorted(n for n in z.namelist() if re.fullmatch(part, n))
    assert names, "not such a file"
    return "".join(html.unescape("".join(re.findall(rf"<{tag}(?: [^>]*)?>([^<]*)<", z.read(n).decode()))) for n in names)


BOX = b"""<p:sp><p:nvSpPr><p:cNvPr id="99" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="609600" y="1371600"/>\
<a:ext cx="10972800" cy="3200000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p>\
<a:r><a:rPr lang="en-GB" sz="1200"/><a:t>Start</a:t></a:r></a:p></p:txBody></p:sp></p:spTree>"""


class App:
    """One file of one app, open in the page. `want`: what the file must hold."""
    kind, path = "", ""

    def __init__(self, s, relay):
        self.s, self.r, self.stem = s, relay, f"c419-{self.kind}-{secrets.token_hex(3)}"
        self.api = s.pw.request.new_context()  # straight to the server, not through the relay
        self.direct = os.environ["SBK_BASE"].rstrip("/")
        self.ask("POST", "/api/login", {"username": "ada", "password": "adapassword"})
        self.make(); self.asked = []

    def ask(self, method, path, data=None, ok=True, **kw):
        r = self.api.fetch(self.direct + path, method=method, data=json.dumps(data) if data is not None else None, headers={**J, **kw.pop("headers", {})}, **kw)
        if ok and r.status >= 300: raise SetupError(f"{method} {path}: {r.status} {r.text()[:200]}")
        return r

    def make(self):
        self.fid = self.ask("POST", f"/api/new?kind={self.kind}&name={self.stem}&folder=&token={self.stem}").json()["id"]

    def open(self):
        s = self.s; s.pg = s.ctx.new_page(); s.pg.bring_to_front()
        s.pg.on("dialog", lambda d: (self.asked.append(d.type), d.accept()))
        s.open(self.kind, path=self.path.format(self.fid))
        s.need(s.wait_for(self.there, 60), f"{self.kind}: the file is open")
        s.pg.wait_for_timeout(2500); s.pg.evaluate("window.__same = 1")

    def copies(self): return [f["name"] for f in self.ask("GET", "/api/files").json()["files"] if self.stem in f["name"] and f["id"] != self.fid]
    def file(self): return self.api.get(f"{self.direct}/api/files/{self.fid}").body()
    def add(self, word): self.s.pg.keyboard.type(" " + word, delay=25); self.want += " " + word
    def finish(self): pass
    def begin(self): pass
    def shell(self): return self.s.snapshot("shell") or {}
    def message(self): sh = self.shell(); return [sh.get("offlineBar"), sh.get("unsent"), sh.get("saved")]


class Docs(App):
    kind, path = "docs", "/docs/?file={}&test"
    want = ""
    def make(self): self.fid = self.ask("POST", f"/api/new?kind=doc&name={self.stem}&folder=&token={self.stem}").json()["id"]
    def there(self): return self.shell().get("page") == "live" and self.shell().get("title")
    def begin(self):
        r = (self.s.snapshot("pageRects") or [[200, 150, 800, 400]])[0]
        self.s.click_xy(r[0] + r[2] / 2, r[1] + 105); self.s.pg.keyboard.press("Control+End")
        if not self.want: self.s.pg.keyboard.type("Start"); self.want = "Start"
    def stored(self): return text_of(self.file(), r"word/document\.xml", "w:t")
    def calm(self): return self.shell().get("saved") == "saved" and not self.shell().get("offlineBar") and not self.shell().get("unsent")
    def offered(self): return bool(self.shell().get("unsent"))


class Slides(App):
    kind, path = "slides", "/slides/?file={}&test"
    want, typing = "", None
    def make(self):
        super().make()  # a blank presentation has no text box to type in: a copy of it gets one
        src, out = zipfile.ZipFile(io.BytesIO(self.file())), io.BytesIO()
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
            for i in src.infolist():
                d = src.read(i.filename)
                z.writestr(i, d.replace(b"</p:spTree>", BOX) if i.filename == "ppt/slides/slide1.xml" else d)
        r = self.api.post(f"{self.direct}/api/files?folder=&name={self.stem}-box.pptx", data=out.getvalue())
        if r.status >= 300: raise SetupError(f"presentation: {r.status} {r.text()[:200]}")
        self.ask("DELETE", f"/api/files/{self.fid}"); self.fid = r.json()["id"]
    def there(self): return self.shell().get("serverName") and self.s.snapshot("shapeDump")
    def begin(self):
        if self.typing == self.s.pg: return  # still in the text box
        self.want, self.typing = self.want or "Start", self.s.pg
        self.s.pg.mouse.dblclick(758, 360); self.s.pg.wait_for_timeout(500); self.s.pg.keyboard.press("Control+End")
    def stored(self): return text_of(self.file(), r"ppt/slides/slide\d+\.xml", "a:t")
    def calm(self): return self.shell().get("saved") == "saved" and not any(d["dirty"] for d in self.s.snapshot("documents") or [{"dirty": True}])
    def offered(self): return False


class Notes(App):
    kind, path = "notes", "/?test=&notes={}"
    def make(self): self.fid, self.want, self.gone = self.ask("POST", "/api/notes", {"name": self.stem}).json()["id"], [], []
    def me(self): return self.s.snapshot("home.notes") or {}
    def there(self): return self.me().get("open") and self.me().get("id") == self.fid
    def click(self, name):
        r = self.s.wait_for(lambda: self.s.snapshot("targets").get(name), 10, 0.1)
        self.s.need(r, f"{name} is on the page"); self.s.pg.mouse.click(r[0], r[1])
    def until(self, what, name, done):
        """Clicks `name()` until `done`: the line "can't be reached" comes and goes above the wall, so what was read may have moved since."""
        for _ in range(4):
            if done() or (self.click(name()) or self.s.wait_for(done, 2, 0.1)): return
            print(f"  clicked again: {what}", flush=True)
        self.s.need(False, what, self.me())
    def add(self, word):
        self.until("the box is open with the cursor in it", lambda: "notes:new-text" if "notes:new-text" in self.s.snapshot("targets") else "notes:new", lambda: self.me().get("draftFocus"))
        self.s.pg.keyboard.type(word, delay=25); chars = lambda: self.me().get("draftChars")  # noqa: E731
        self.s.need(self.s.wait_for(lambda: chars() == len(word), 5, 0.1), "every letter typed is in the box", chars())
        self.want.append(word); self.until("the note is added", lambda: "notes:add", lambda: not chars())
    def copies(self): return [f["name"] for f in self.ask("GET", "/api/notes").json().get("notebooks", []) if self.stem in f["name"] and f["id"] != self.fid]
    def on_server(self): return self.api.get(f"{self.direct}/api/notes/{self.fid}").json()["notes"]
    def stored(self): return sorted(n["text"] for n in self.on_server() if n["state"] == "active")
    def calm(self): m = self.me(); return not (m.get("dirty") or m.get("pending") or m.get("error") or m.get("waiting") or m.get("itemOps") or m.get("opHeld"))
    def message(self): m = self.me(); return [m.get("error"), m.get("waiting"), "dirty" if m.get("dirty") else "", *m.get("itemOps", [])]
    def delete(self, word, undo):
        """Opens the note that says `word` and deletes it; `undo`: and brings it back from the message bar."""
        nid = next(n["id"] for n in self.me()["notes"] if n["text"] == word)
        card = lambda: f"notes:card:{[n['id'] for n in self.me()['notes']].index(nid)}"  # noqa: E731
        self.until("that note is open", card, lambda: self.me().get("noteDialog") == nid); self.s.pg.wait_for_timeout(300)
        self.until("the note is deleted", lambda: "notes:note-delete", lambda: not self.me().get("noteDialog")); self.want.remove(word)
        self.s.need(self.s.wait_for(lambda: word not in [n["text"] for n in self.me()["notes"]], 10, 0.1), "the note is off the wall")
        if undo:
            self.click("message:undo"); self.want.append(word)
            self.s.need(self.s.wait_for(lambda: word in [n["text"] for n in self.me()["notes"]], 10, 0.1), "Undo put it back")
        else: self.gone.append(word)
    def offered(self): return False


class Kanban(App):
    kind, path = "kanban", "/?test=&board={}"
    want, typing = "", None
    def make(self):
        self.fid = self.ask("POST", f"/api/new?kind=board&name={self.stem}&folder=&token={self.stem}").json()["id"]
        r = self.api.get(f"{self.direct}/api/files/{self.fid}"); b = r.json()
        card = {"title": "one", "number": None, "description": "", "label": "", "due": "", "checklist": [], "uid": 1}
        b["columns"] = [{"name": "To do", "limit": None, "cards": [card]}]
        self.ask("PUT", f"/api/files/{self.fid}", b, headers={"If-Match": r.headers["etag"].strip('"')})
    def me(self): return self.s.snapshot("home.kanban") or {}
    click = Notes.click
    def there(self): return "kanban:card:0:0" in self.s.snapshot("targets")
    def begin(self):
        if self.typing == self.s.pg: return  # the cursor is still behind the last word (Ctrl+End only goes to the end of the line here)
        self.typing = self.s.pg; self.click("kanban:expand:0:0"); self.s.pg.wait_for_timeout(700)
        self.click("kanban:card-description"); self.s.pg.wait_for_timeout(300); self.s.pg.keyboard.press("Control+End")
        if not self.want: self.s.pg.keyboard.type("start", delay=25); self.want = "start"
    def stored(self): return self.api.get(f"{self.direct}/api/files/{self.fid}").json()["columns"][0]["cards"][0]["description"]
    def calm(self): m = self.me(); return not m.get("dirty") and not m.get("pending") and not m.get("error") and not m.get("notice")
    def message(self): m = self.me(); return [m.get("error"), m.get("notice"), "dirty" if m.get("dirty") else ""]
    def offered(self): return False


APPS = {"docs": Docs, "slides": Slides, "notes": Notes, "kanban": Kanban}


def shown(v): return v if isinstance(v, list) else re.sub(r"\s+", " ", v).strip()


def differs(got, want):
    got, want = shown(got), shown(want)
    if isinstance(got, list): return {"missing": sorted(set(want) - set(got)), "extra": [g for g in got if got.count(g) > 1 or g not in want]}
    i = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
    return {"at": i, "file": got[max(0, i - 20):i + 60], "wanted": want[max(0, i - 20):i + 60], "lengths": (len(got), len(want))}


def one_round(a, moment, word):
    """Types through one restart. Returns what is wrong afterwards (empty: nothing)."""
    s, r = a.s, a.r; downs = r.downs; a.begin()
    if moment == "quiet":
        s.need(s.wait_for(lambda: a.calm(), 40, 0.2), "all saved before the restart", a.message()); r.restart()
    elif moment in ("delete", "undo"): r.arm("answer")
    elif moment not in ("typing", "picture"): r.arm(moment)
    if moment == "picture":
        s.hook("insert.picture", data=base64.b64encode(picture(1300)).decode()); r.arm("sending", 1 << 20)
        s.pg.keyboard.press("Control+End")  # the picture is selected now: typing would replace it
    start, k, back = time.time(), 0, None
    while time.time() - start < 90:
        k += 1; a.add(f"{word}{k:03d}")
        if moment == "typing" and k == 2: r.restart()
        if moment in ("delete", "undo") and k == 3: a.delete(f"{word}001", moment == "undo")
        if r.downs > downs and r.up and back is None: back = time.time()
        if back and time.time() - back > 3 and k >= 8: break
    s.need(r.caught.is_set(), f"{moment}: the moment came", r.log[-12:])
    s.need(back, f"{moment}: a restart was seen", r.log[-12:])
    s.need(moment not in ("answer", "delete", "undo") or r.stored, "the save was stored and its answer held", r.log[-12:])
    a.finish(); wrong = {}
    want = sorted(a.want) if isinstance(a.want, list) else a.want
    if not s.wait_for(lambda: shown(a.stored()) == shown(want) and a.calm(), SETTLE, 0.5):
        if shown(a.stored()) != shown(want): wrong["file"] = differs(a.stored(), want)
        if not a.calm(): wrong["message"] = a.message()
    if moment == "picture":
        size = max([i.file_size for i in zipfile.ZipFile(io.BytesIO(a.file())).infolist() if "media/" in i.filename] or [0])
        print(f"  the picture in the file: {size} bytes", flush=True)
        if size < 1 << 20: wrong["picture"] = size
    if a.kind == "notes" and (left := [w for w in a.gone if not any(n["text"] == w and n["state"] == "binned" for n in a.on_server())]): wrong["not in the Bin"] = left
    if a.copies():
        wrong["copies"] = a.copies()
        if a.kind in ("docs", "slides"):  # is everything typed at least in the copy?
            own, file = a.fid, next(f for f in a.ask("GET", "/api/files").json()["files"] if a.stem in f["name"] and f["id"] != a.fid)
            a.fid = file["id"]; wrong["the copy holds everything"] = shown(a.stored()) == shown(want); a.fid = own
    if s.pg.evaluate("window.__same") != 1: wrong["reloaded"] = True
    if wrong and a.kind == "notes" and not LOSE and "notes:retry" in s.snapshot("targets"):
        a.click("notes:retry"); s.wait_for(a.calm, 20)
        wrong["after Try again"] = "all there" if a.stored() == want else differs(a.stored(), want)
    s.shot(f"{BR}-{a.kind}-{moment}")
    print(f"  {k} words typed; {[x for x in r.log if x[0] >= start - r.t0][:40]}", flush=True)
    return wrong


def close_round(a):
    """The tab is closed 3 s after the server went away, while typing."""
    s, r = a.s, a.r; other, downs = s.pg, r.downs; a.open(); a.begin(); a.add("before001")
    s.need(s.wait_for(lambda: a.calm(), 40, 0.2), "saved before", a.message())
    a.add("close001"); a.add("close002"); r.restart(); gone = None
    k = 2
    while gone is None or time.time() - gone < 3:
        k += 1; a.add(f"close{k:03d}")
        if gone is None and r.downs > downs: gone = time.time()
        if k > 200: raise SetupError("no restart seen")
    del a.asked[:]; pg = s.pg; pg.close(run_before_unload=True); end = time.time() + 15
    while not pg.is_closed() and time.time() < end: other.wait_for_timeout(100)
    s.need(pg.is_closed(), "the tab is closed"); warned = "beforeunload" in a.asked
    s.pg = other; s.need(s.wait_for(lambda: r.up, 60), "the server is back")
    other.wait_for_timeout(3000); a.open(); last = f"close{k:03d}"
    there, offered = last in str(a.stored()), a.offered()
    s.shot(f"{BR}-{a.kind}-close")
    print(f"  close: warned={warned} there={there} offered={offered}", flush=True)
    return {} if warned or there or offered else {"lost without a word": last}


def main():
    host = os.environ["SBK_BASE"].split("//")[1].rstrip("/").split(":")
    relay = Relay((host[0], int(host[1])))
    fails = blind = 0
    for name in ARGS.get("apps", "docs,slides,notes,kanban").split(","):
        cases = ARGS["cases"].split(",") if "cases" in ARGS else MOMENTS + {"docs": ["picture"], "notes": ["delete", "undo"]}.get(name, []) + ["close"]
        a = None
        for n, case in enumerate(cases, 1):
            try:
                if a and case == "close": s.close(); a = None  # a file of its own
                if a is None:
                    relay.block = False; s = Session(BR, base=os.environ["SBK_BASE"], outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light")
                    s.base = relay.base; s.sign_in("ada", "adapassword"); a = APPS[name](s, relay); a.open()
                wrong = close_round(a) if case == "close" else one_round(a, case, f"{case[:2]}{n}w")
                print(f"{'FAIL' if wrong else 'PASS'} [{BR}] {name} {case} {json.dumps(wrong)[:900] if wrong else ''}", flush=True); fails += bool(wrong)
            except SetupError as e: wrong = True; blind += 1; print(f"INVALID: [{BR}] {name} {case}: {str(e)[:900]}", flush=True)
            except Exception as e: wrong = True; blind += 1; traceback.print_exc(); print(f"INVALID: [{BR}] {name} {case}: {type(e).__name__}: {str(e)[:500]}", flush=True)
            if wrong:  # the next case begins with a new file
                try: s.close()
                except Exception: Session._open = False
                a = None
        if a: s.close()
    print(f"DONE fails={fails} invalid={blind} restarts asked={relay.n} seen={relay.downs}", flush=True)
    sys.exit(1 if fails else 3 if blind else 0)


main()
