#!/usr/bin/env python3
"""Card 700: what is typed in an open note, or in the "Take a note" box, is saved while somebody types.

Real keyboard, in SBK_BROWSER (chromium or firefox), each case with new people of its own:
 pause   words are typed in a note and left: saved without Done, the note stays open, Ctrl+Z works. The page ends without a
         word, and a new one shows them.
 slip    everything selected and one letter typed: that waits for Done.
 row     words in "List item" are a row after Enter, or when the tab is hidden, and not before.
 hidden  the tab is hidden right after a key, while somebody else changed another note: both are saved without a frame being
         drawn. (Every page of a scripted browser counts as visible, so the script says it is hidden.)
 tab     the same in a browser nobody steers, with real clicks and keys: Ctrl+T right after a key hides the tab.
 box     the same in the "Take a note" box: saved at a pause and when the tab is hidden, one note after "Add note", none for an
         empty box, in the Bin if it was emptied, and there after the page ended.
 limits  "Checklist" pressed on and off gives a text its layout back; a label typed without Enter is on the note at Done; a row
         with a letter too many stays whole in the box, also while another note is opened from the wall.
 killed  words are typed and left, the browser is killed, and a new one on the same profile shows them.
Args: [CASES comma].  Run by starbase-browser-kit."""
import base64, json, os, re, secrets, shutil, signal, socket, struct, subprocess, sys, tempfile, time, urllib.request
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ALL = ("pause", "slip", "row", "hidden", "box", "limits", "tab", "killed")
CASES = next((a.split(",") for a in sys.argv[1:] if set(a.split(",")) <= set(ALL)), ALL)
BR = os.environ.get("SBK_BROWSER") or "chromium"
T = "2026-12-24T06:00:00.000Z"
res = []


def js(r):
    assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
    return r.json()


def note(nid, title, text, **more):
    return {"id": nid, "title": title, "text": text, "state": "active", "created": T, "modified": T, **more}


class Plain:
    """A browser started as a person starts it: Playwright keeps every page "visible". Only read through its debug port
    (Chromium: CDP, Firefox: WebDriver BiDi); clicks and keys come from the X display."""

    def __init__(self, exe, profile, url):
        with socket.socket() as f:
            f.bind(("127.0.0.1", 0))
            self.port = f.getsockname()[1]
        own = (["--no-remote", "--profile", profile, "--width", "1300", "--height", "900"] if BR == "firefox" else
               [f"--user-data-dir={profile}", "--no-sandbox", "--no-first-run", "--no-default-browser-check", "--enable-unsafe-swiftshader", "--window-size=1300,900", "--window-position=0,0"])
        if BR == "chromium" and os.environ.get("SBK_GPU"):  # as starbase_ui starts it
            own += ["--ignore-gpu-blocklist", "--enable-gpu-rasterization", "--use-gl=angle", "--use-angle=vulkan", "--enable-features=Vulkan"]
        self.p = subprocess.Popen([exe, *own, f"--remote-debugging-port={self.port}", url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        self.n, self.ws = 0, None
        end = time.time() + 60
        while not self.ws:
            try:
                self.attach(url)
            except (OSError, StopIteration):
                assert time.time() < end, "the browser never answered"
                time.sleep(0.5)

    def attach(self, url):
        if BR == "firefox":
            self.connect("/session")
            self.ask("session.new", capabilities={})
            self.at = self.ask("browsingContext.getTree")["contexts"][0]["context"]
        else:
            pages = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json", timeout=5).read())
            path = next(p for p in pages if p["type"] == "page" and p["url"].startswith(url[:20]))["webSocketDebuggerUrl"]
            self.connect("/" + path.split("/", 3)[3])

    def connect(self, path):
        ws = socket.create_connection(("127.0.0.1", self.port), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        ws.sendall(f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{self.port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        self.f = ws.makefile("rb")
        if b" 101 " not in self.f.readline():
            raise OSError("no websocket")
        while self.f.readline() not in (b"\r\n", b""):
            pass
        self.ws = ws

    def ask(self, method, **params):
        self.n += 1
        d, mask = json.dumps({"id": self.n, "method": method, "params": params}).encode(), os.urandom(4)
        size = bytes([0x80 | len(d)]) if len(d) < 126 else bytes([0x80 | 126]) + struct.pack(">H", len(d))
        self.ws.sendall(b"\x81" + size + mask + bytes(c ^ mask[i % 4] for i, c in enumerate(d)))
        while True:
            got, last = b"", False
            while not last:
                a, b = self.f.read(2)
                last, n = a & 0x80, b & 0x7F
                n = struct.unpack(">H", self.f.read(2))[0] if n == 126 else struct.unpack(">Q", self.f.read(8))[0] if n == 127 else n
                part = self.f.read(n)
                got += part if a & 0x0F in (0, 1) else b""
            m = json.loads(got) if got else {}
            if m.get("id") == self.n:
                assert "result" in m, m
                return m["result"]

    def js(self, code):
        """The value of `code` in the page, sent as text."""
        code = f"(async () => JSON.stringify(await ({code})))()"
        if BR == "firefox":
            r = self.ask("script.evaluate", expression=code, target={"context": self.at}, awaitPromise=True)
        else:
            r = self.ask("Runtime.evaluate", expression=code, awaitPromise=True, returnByValue=True)
        v = r.get("result", {}).get("value")
        return json.loads(v) if v else None

    def state(self):
        return json.loads(self.js("window.starsheets ? starsheets.wait(starsheets.state()) : '{}'")).get("ok") or {}

    def click(self, name):
        assert until(lambda: name in (self.state().get("targets") or {}), 20), f"{name} never showed"
        time.sleep(1)
        x, y = self.state()["targets"][name][:2]
        ox, oy = self.js("[mozInnerScreenX, mozInnerScreenY]" if BR == "firefox" else "[screenX + (outerWidth - innerWidth) / 2, screenY + outerHeight - innerHeight]")
        subprocess.run(["xdotool", "mousemove", str(round(ox + x)), str(round(oy + y))], check=True)
        time.sleep(0.3)
        subprocess.run(["xdotool", "click", "1"], check=True)
        time.sleep(0.8)

    def kill(self):
        os.killpg(self.p.pid, signal.SIGKILL)
        self.p.wait()


def until(fn, secs):
    end = time.time() + secs
    while time.time() < end:
        try:
            if v := fn():
                return v
        except (OSError, ValueError, TypeError, KeyError):
            pass
        time.sleep(0.2)
    return False


def keys(*what):
    subprocess.run(["xdotool", *what], check=True)


def run(case):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        rq = s.ctx.request

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:500], flush=True)

        nt = lambda: dig(s.snapshot(), "home", "notes") or {}
        idle = lambda: nt().get("open") and not any(nt().get(k) for k in ("dirty", "pending", "error", "waiting", "itemOps"))

        def person(name):
            u, p = name + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            admin = s.b.new_context()
            js(admin.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            js(admin.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": name.title(), "password": p}), headers=H))
            admin.close()
            return u, p

        def notebook(name, notes, labels=()):
            nb = js(rq.post(s.base + "/api/notes", data=json.dumps({"name": name}), headers=H))["id"]
            r = rq.get(f"{s.base}/api/notes/{nb}")
            body = {**r.json(), "notes": notes, "labels": list(labels)}
            js(rq.put(f"{s.base}/api/notes/{nb}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
            return nb

        stored = lambda nb: js(rq.get(f"{s.base}/api/notes/{nb}"))
        of = lambda nb, nid: next((n for n in stored(nb)["notes"] if n["id"] == nid), None)

        def show(nb):
            s.open("drive", path=f"/?test=&notes={nb}")
            assert s.wait_for(lambda: nt().get("id") == nb and idle(), 40), f"the notebook shows: {nt()}"

        with s.setup():
            me = person("nia")
            s.sign_in(*me)

        def type_in(nid, words, done=True):
            s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index(nid)}")
            assert s.wait_for(lambda: nt().get("noteDialog") == nid, 10), nt()
            s.click_text("notes:note-text")
            s.pg.keyboard.press("Control+End")
            s.pg.keyboard.type(words, delay=30)
            if done:
                s.pg.wait_for_timeout(300)
                s.click_text("notes:note-done")

        texts = lambda: sorted(n["text"] for n in stored(nb)["notes"] if n["state"] == "active")

        if case == "pause":
            with s.setup():
                nb = notebook("Pause", [note("n1", "Eggs", "six"), note("n2", "Milk", "oat")])
                show(nb)
            type_in("n1", " brown ones", done=False)
            rec("saved without Done, the note still open", s.wait_for(lambda: of(nb, "n1")["text"] == "six brown ones", 12) and nt().get("noteDialog") == "n1", (stored(nb), nt()))
            s.pg.keyboard.type(" and more", delay=30)
            s.pg.keyboard.press("Control+z")
            s.pg.wait_for_timeout(500)
            rec("Ctrl+Z still works", s.wait_for(lambda: of(nb, "n1")["text"].startswith("six") and not of(nb, "n1")["text"].endswith("more"), 12), stored(nb))
            s.pg.keyboard.type("!", delay=30)
            assert s.wait_for(lambda: of(nb, "n1")["text"].endswith("!"), 12), stored(nb)
            last = of(nb, "n1")["text"]
            s.shot(f"{BR}-pause")
            dead, s.pg = s.pg, s.ctx.new_page()
            dead.close(run_before_unload=False)
            show(nb)
            rec("the page ended: the words are there", last in [n["text"] for n in nt()["notes"]] and len(nt()["notes"]) == 2, nt())
            return

        # A scripted browser keeps every page "visible": the script says it is hidden.
        hide = lambda on: s.pg.evaluate(
            """on => { for (const [k, v] of [["hidden", on], ["visibilityState", on ? "hidden" : "visible"]])
            Object.defineProperty(document, k, { configurable: true, get: () => v }); document.dispatchEvent(new Event("visibilitychange")); }""", on)

        if case == "slip":
            with s.setup():
                nb = notebook("Slip", [note("n1", "Eggs", "six brown ones and a box of milk")])
                show(nb)
            type_in("n1", "", done=False)
            s.pg.keyboard.press("Control+a")
            s.pg.keyboard.type("x", delay=30)
            s.pg.wait_for_timeout(4000)
            rec("not saved by itself", of(nb, "n1")["text"].startswith("six brown"), stored(nb))
            s.click_text("notes:note-done")
            rec("Done saves it", s.wait_for(lambda: of(nb, "n1")["text"] == "x", 12), stored(nb))
            return

        if case == "row":
            with s.setup():
                nb = notebook("Row", [note("n1", "Shop", "", items=[[False, "one"]])])
                show(nb)
            rows = lambda: sorted(i[1] for i in of(nb, "n1").get("items") or [])
            s.click_text("notes:card:0")
            assert s.wait_for(lambda: nt().get("noteDialog") == "n1", 10), nt()
            s.click_text("notes:item-new")
            s.pg.keyboard.type("mil", delay=30)
            s.pg.wait_for_timeout(4000)
            rec("no Enter yet: not saved", rows() == ["one"], stored(nb))
            with s.setup():
                r = rq.get(f"{s.base}/api/notes/{nb}")
                body = r.json()
                body["notes"][0]["items"].append([False, "bread"])
                js(rq.put(f"{s.base}/api/notes/{nb}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
            s.pg.keyboard.type("k", delay=30)
            s.pg.wait_for_timeout(300)
            s.pg.keyboard.press("Enter")
            rec("Enter, somebody else saved first: one whole row", s.wait_for(lambda: rows() == ["bread", "milk", "one"], 12), stored(nb))
            s.pg.keyboard.type("eggs", delay=30)
            s.pg.wait_for_timeout(200)
            before = rows()
            hide(True)
            rec("the tab is hidden: a row", s.wait_for(lambda: rows() == ["bread", "eggs", "milk", "one"], 12) and "eggs" not in before, (before, stored(nb)))
            hide(False)
            s.pg.wait_for_timeout(500)
            s.pg.keyboard.type("x", delay=30)
            s.pg.wait_for_timeout(300)
            s.pg.keyboard.press("Backspace")
            s.pg.wait_for_timeout(300)
            # The first Esc leaves the field, the next one closes the note.
            s.pg.keyboard.press("Escape")
            s.pg.wait_for_timeout(300)
            s.pg.keyboard.press("Escape")
            rec("closed: the same rows, nothing unsaved", s.wait_for(lambda: idle() and not nt().get("noteDialog"), 12) and rows() == ["bread", "eggs", "milk", "one"], (rows(), nt()))
            return

        if case == "hidden":
            with s.setup():
                nb = notebook("Hidden", [note("n1", "Eggs", "six"), note("n2", "Milk", "oat")])
                show(nb)
                # Changed by another page meanwhile: the save of the hidden tab is refused first.
                r = rq.get(f"{s.base}/api/notes/{nb}")
                body = r.json()
                next(n for n in body["notes"] if n["id"] == "n2")["text"] = "oat barista"
                js(rq.put(f"{s.base}/api/notes/{nb}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
            type_in("n1", " brown", done=False)
            s.pg.wait_for_timeout(200)
            before = of(nb, "n1")["text"]
            hide(True)
            t = s.pg.evaluate("performance.now()")
            both = lambda: texts() == ["oat barista", "six brown"]
            ok = False
            while not (ok := both()) and s.pg.evaluate("performance.now()") - t < 8000:
                s.pg.wait_for_timeout(100)
            rec("the tab is hidden: saved, with what somebody else changed", ok and before == "six", (before, stored(nb)))
            hide(False)
            rec("shown again: the note is open, nothing unsaved", s.wait_for(lambda: idle() and nt().get("noteDialog") == "n1", 12), nt())
            s.pg.keyboard.type(" ones", delay=30)
            rec("and typing goes on there", s.wait_for(lambda: texts() == ["oat barista", "six brown ones"], 12), stored(nb))
            return

        if case == "limits":
            layout = "web:\n\n    image: a\n        port: 1"
            with s.setup():
                nb = notebook("Limits", [note("n1", "Setup", layout), note("n2", "Eggs", "six")], ["Home"])
                show(nb)
            s.click_text("notes:card:0")
            assert s.wait_for(lambda: nt().get("noteDialog") == "n1", 10), nt()
            s.click_text("notes:note-list")
            rec("saved as a checklist", s.wait_for(lambda: len(of(nb, "n1").get("items") or []) == 3, 12), stored(nb))
            s.click_text("notes:note-list")
            s.click_text("notes:note-label-new")
            s.pg.keyboard.type("Work", delay=30)
            s.pg.wait_for_timeout(300)
            s.click_text("notes:note-done")
            rec("back again, Done: the same layout", s.wait_for(lambda: idle() and of(nb, "n1")["text"] == layout, 12) and not of(nb, "n1").get("items"), stored(nb))
            rec("the label without Enter is on it", of(nb, "n1").get("labels") == ["Work"] and stored(nb)["labels"] == ["Home", "Work"], stored(nb))
            s.click_text("notes:new-list")
            s.pg.wait_for_timeout(500)
            s.pg.keyboard.type("w" * 1001, delay=2)
            assert s.wait_for(lambda: nt().get("draftChars") == 1001, 30), nt()
            s.pg.wait_for_timeout(2000)
            s.shot(f"{BR}-limits-row")
            # Typed slower than ten seconds, a beginning of the row is saved on the way: that is right. Cut at the limit is not.
            kept = [len(i[1]) for n in stored(nb)["notes"] for i in n.get("items") or []]
            rec("a letter too many: not saved, not cut", all(k < 1000 for k in kept) and nt().get("draftOpen"), kept)
            s.click_text("notes:card:0")
            rec("a note opens all the same", s.wait_for(lambda: nt().get("noteDialog") == "n1", 10), nt())
            s.shot(f"{BR}-limits-over")
            s.click_text("notes:note-done")
            rec("closed: the box has all of it", s.wait_for(lambda: nt().get("draftOpen") and nt().get("draftChars") == 1001, 10), nt())
            s.click_text("notes:new-text")
            s.pg.keyboard.press("Control+End")
            s.pg.keyboard.press("Backspace")
            s.pg.wait_for_timeout(500)
            s.click_text("notes:add")
            rec("one letter less: a note", s.wait_for(lambda: idle() and [len(i[1]) for n in stored(nb)["notes"] for i in n.get("items") or []] == [1000], 12), str(stored(nb))[:300])
            return

        if case == "box":
            with s.setup():
                nb = notebook("Box", [note("n1", "Eggs", "six")])
                js(rq.put(f"{s.base}/api/notes/{nb}/share", data=json.dumps({"people": {"ada": "edit"}}), headers=H))
                show(nb)
            # Shared with somebody: the empty box says so, before anything is typed.
            rec("the empty box says that others see it", s.wait_for(lambda: nt().get("boxHint") == "Take a note… Others see it as you write", 12), nt())
            s.shot(f"{BR}-box-hint")
            wall = lambda: [n["text"] for n in nt()["notes"]]
            typed = lambda words: s.pg.keyboard.type(words, delay=30)
            s.click_text("notes:new-text")
            typed("flour")
            rec("saved without Add note", s.wait_for(lambda: texts() == ["flour", "six"], 12), stored(nb))
            rec("it stands in the box, not under it too", s.wait_for(idle, 12) and nt()["draftOpen"] and nt()["draftChars"] == 5 and wall() == ["six"] and not nt()["noteDialog"], nt())
            s.shot(f"{BR}-box")
            typed(" and yeast")
            s.pg.wait_for_timeout(300)
            s.click_text("notes:add")
            rec("Add note: one note", s.wait_for(lambda: idle() and texts() == ["flour and yeast", "six"], 12) and wall() == ["flour and yeast", "six"] and not nt()["draftChars"], (stored(nb), nt()))
            s.click_text("notes:new-text")
            typed("tea")
            s.pg.wait_for_timeout(200)
            before = texts()
            hide(True)
            rec("the tab is hidden: saved", s.wait_for(lambda: "tea" in texts(), 12) and "tea" not in before, (before, stored(nb)))
            hide(False)
            s.pg.wait_for_timeout(500)
            for _ in "tea":
                s.pg.keyboard.press("Backspace")
                s.pg.wait_for_timeout(100)
            s.click_text("notes:title:count")
            rec("emptied and left: in the Bin", s.wait_for(lambda: idle() and texts() == ["flour and yeast", "six"], 12) and [n["text"] for n in stored(nb)["notes"] if n["state"] == "binned"] == ["tea"], (stored(nb), nt()))
            s.click_text("notes:new-text")
            typed("  ")
            s.pg.wait_for_timeout(2500)
            s.click_text("notes:title:count")
            rec("no words: no note", s.wait_for(lambda: idle() and not nt()["draftOpen"], 12) and len(stored(nb)["notes"]) == 3, (stored(nb), nt()))
            s.click_text("notes:new-list")
            typed("milk")
            s.pg.keyboard.press("Enter")
            typed("bread")
            rows = lambda: [n["items"] for n in stored(nb)["notes"] if n.get("items")]
            rec("a checklist: its lines are rows", s.wait_for(lambda: rows() == [[[False, "milk"], [False, "bread"]]], 12), stored(nb))
            dead, s.pg = s.pg, s.ctx.new_page()
            dead.close(run_before_unload=False)
            show(nb)
            rec("the page ended: it is on the wall", len(nt()["notes"]) == 3 and nt()["notes"][0]["items"] == [[False, "milk"], [False, "bread"]], nt())
            return

        # A browser nobody steers. Playwright's own one goes first, so that the clicks and keys have one window to go to.
        rq = s.pw.request.new_context()
        js(rq.post(s.base + "/api/login", data=json.dumps({"username": me[0], "password": me[1]}), headers=H))
        exe = shutil.which("firefox-esr") if BR == "firefox" else s.pw.chromium.executable_path
        s.b.close()
        nb = notebook("Plain", [note("n1", "Eggs", "six"), note("n2", "Milk", "oat")])
        profile = tempfile.mkdtemp(prefix="card700-")
        b = None

        def start():
            b = Plain(exe, profile, f"{s.base}/?test=&notes={nb}")
            assert until(lambda: b.js("document.readyState") == "complete", 60), "no page"
            login = json.dumps({"username": me[0], "password": me[1]})
            assert b.js(f"fetch('/api/login', {{method: 'POST', headers: {{'content-type': 'application/json'}}, body: {json.dumps(login)}}}).then(r => r.status)") == 200
            b.js("setTimeout(() => location.reload(), 50) && 0")
            time.sleep(2)
            shown = until(lambda: (dig(b.state(), "home", "notes") or {}).get("id") == nb, 60)
            assert shown, "the notebook never showed: " + str(b.js("[location.href, typeof starsheets, document.body.innerText.slice(0, 200), !!document.createElement('canvas').getContext('webgl2')]"))
            return b

        try:
            b = start()
            where = lambda: dig(b.state(), "home", "notes")
            b.click("notes:card:0")
            assert until(lambda: where().get("noteDialog") == "n1", 10), where()
            b.click("notes:note-text")
            keys("key", "ctrl+End")
            if case == "tab":
                r = rq.get(f"{s.base}/api/notes/{nb}")
                body = r.json()
                next(n for n in body["notes"] if n["id"] == "n2")["text"] = "oat barista"
                js(rq.put(f"{s.base}/api/notes/{nb}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
                seen = b.js("document.visibilityState")
                keys("type", "--delay", "30", " brown")
                keys("key", "ctrl+t")
                before = texts()
                hidden = until(lambda: b.js("document.visibilityState") == "hidden", 5)
                rec("Ctrl+T really hides the tab", hidden and seen == "visible", (seen, hidden))
                rec("saved there, with what somebody else changed", until(lambda: texts() == ["oat barista", "six brown"], 10) and "six brown" not in before, (before, stored(nb)))
                rec("still hidden", b.js("document.visibilityState") == "hidden")
                keys("key", "ctrl+w")
                rec("back: the note is open, nothing unsaved", until(lambda: b.js("document.visibilityState") == "visible" and where()["noteDialog"] == "n1" and not where()["dirty"], 10), where())
                b.click("notes:note-text")
                keys("key", "ctrl+End")
                keys("type", "--delay", "30", " ones")
                rec("and typing goes on there", until(lambda: texts() == ["oat barista", "six brown ones"], 12), stored(nb))
            else:
                keys("type", "--delay", "30", " brown ones")
                time.sleep(4)
                b = b.kill()
                b = start()
                got = [n["text"] for n in where()["notes"]]
                rec("killed four seconds after the last key: the words are there", got == ["six brown ones", "oat"] and texts() == ["oat", "six brown ones"], (got, stored(nb)))
        finally:
            if b:
                b.kill()
            shutil.rmtree(profile, ignore_errors=True)


broken = None
for c in CASES:
    try:
        run(c)
    except Exception as e:  # the other cases still run; the first fault ends the script
        print(f"STOPPED [{BR}] {c}: {type(e).__name__}: {str(e)[:400]}", flush=True)
        broken = broken or e
    Session._open = False
if broken:
    raise broken
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
