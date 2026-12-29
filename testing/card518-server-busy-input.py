#!/usr/bin/env python3
"""Card 518 real-browser check: pages opened while the server is starting or busy come up by themselves once it answers.
The page reaches the test server through a small relay in this script, which answers 503 (or closes the connection without an
answer) to everything under /api/ while `busy` is on. Pages themselves still load, as from a proxy or the browser's own copy.
  drive   Drive is opened while the server is busy: a quiet line, then the files, without a reload
  public  a public link of a spreadsheet, a document and a presentation in a private window: the file comes by itself
  live    two tabs of one spreadsheet: the server goes away just as the first tab joins; afterwards each sees what the other types
  none    a server that answers but has no live editing: the tab stops trying and saves the usual way (as before), also what was
          typed before it stopped, and when the server first keeps the question waiting without an answer
  new     a new spreadsheet gets a row put in before it joined; its page is left, the person stays; the row is there once
Run: SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card518-server-busy-input.py
With the words "live new" after it only those run. Exit 1 on any FAIL, 3 when the set-up fails."""
import io, json, os, re, secrets, socket, sys, threading, time, zipfile
from urllib.parse import urlparse
from starbase_browser import session, _login

BR = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []
CASES = sys.argv[1:] or ["drive", "public", "live", "none", "new"]
PAGE = re.compile(r"^/api/public/[^/]+$")  # the link itself: it only sends the browser on to the page


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"{BR} {what} | {str(d)[:400]}", flush=True)
    if not ok: FAILS.append(what)
    return ok


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup:", what, str(d)[:300], flush=True); sys.exit(3)


class Relay:
    """One request for each connection. `busy`: None, 503, or 0 (closed without an answer). `trip`: the server becomes busy at
    the first request for live editing. `no_live`: only that address is refused.
    `hold`: connections for live editing are kept waiting. `mute`: api/info is kept waiting without an answer until the page gives up."""

    def __init__(self, base):
        u = urlparse(base); self.target = (u.hostname, u.port or 80)
        self.busy, self.trip, self.no_live, self.log, self.t0 = None, None, False, [], time.time()
        self.hold = self.mute = False
        self.ls = socket.create_server(("127.0.0.1", 0), backlog=128)
        self.base = f"http://{u.hostname}:{self.ls.getsockname()[1]}"
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self):
        while True:
            c, _ = self.ls.accept(); threading.Thread(target=self.serve, args=(c,), daemon=True).start()

    def times(self, path, status=None): return [round(t, 2) for t, p, s in list(self.log) if path in p and status in (None, s)]

    def serve(self, c):
        up = None
        try:
            d = b""
            while b"\r\n\r\n" not in d:
                x = c.recv(65536)
                if not x: return
                d += x
            head, body = d.split(b"\r\n\r\n", 1); path = head.split(b" ")[1].decode()
            live = path.startswith("/api/live"); api = path.startswith("/api/") and not PAGE.match(path)
            if live and self.trip is not None: self.busy, self.trip = self.trip, None
            if live and self.hold:
                self.log.append((time.time() - self.t0, path, -1))
                while self.hold: time.sleep(0.05)
                return
            if self.mute and path.startswith("/api/info"):
                self.log.append((time.time() - self.t0, path, -1)); c.settimeout(40)
                try: c.recv(1)
                except OSError: pass
                return
            if api and (self.busy is not None or live and self.no_live):
                say = 503 if self.busy is None else self.busy
                self.log.append((time.time() - self.t0, path, say))
                if say: c.sendall(b"HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/html\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy")
                return
            up = socket.create_connection(self.target, timeout=10); up.settimeout(None)
            if b"upgrade: websocket" not in head.lower(): head = re.sub(rb"(?i)\r\n(connection|keep-alive):[^\r]*", b"", head) + b"\r\nConnection: close"
            up.sendall(head + b"\r\n\r\n" + body)

            def on():
                try:
                    while (x := c.recv(65536)): up.sendall(x)
                except OSError: pass
            threading.Thread(target=on, daemon=True).start(); first = True
            while (x := up.recv(65536)):
                if first: self.log.append((time.time() - self.t0, path, int(x.split(b" ", 2)[1]))); first = False
                c.sendall(x)
        except (OSError, IndexError, ValueError): pass
        finally:
            for s in (c, up):
                if s:
                    try: s.shutdown(socket.SHUT_RDWR)
                    except OSError: pass
                    s.close()


def wait(fn, secs, every=0.3):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        P.wait_for_timeout(int(every * 1000))
    return None


def tries(path):
    """The questions with a pause before them: a browser repeats a cut connection at once by itself."""
    t = R.times(path); return [x for i, x in enumerate(t) if i == 0 or x - t[i - 1] > 0.35]


def state(p): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}
def run(p, name, **params): return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))
def shot(p, name): f = os.path.join(S.shots, f"card518-{BR}-{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)


def cells(p):
    run(p, "selection.set", range="A1:C6")
    st = state(p)
    return {a: t for a, t in (st.get("cells") or st.get("selection_cells") or []) if t}


def make(kind):
    r = own.post(f"{S.base}/api/new?kind={kind}&name={S.unique('c518' + kind)}&folder=&token=t{secrets.token_hex(5)}")
    setup(r.ok, f"make a {kind}", r.status); return r.json()["id"]


def types(p, cell, text):
    p.bring_to_front(); run(p, "selection.set", range=cell); p.mouse.click(700, 600); run(p, "selection.set", range=cell)
    p.keyboard.type(text, delay=40); p.keyboard.press("Enter"); p.wait_for_timeout(1200)


def in_file(fid):
    z = zipfile.ZipFile(io.BytesIO(own.get(f"{S.base}/api/files/{fid}").body())); return b"".join(z.read(x) for x in z.namelist())


def ready(p): p.wait_for_function("!!window.starsheets", timeout=180_000)


with session(browser=BR, verify_theme=False) as S:
    R = Relay(S.base)
    ada = S.browser.new_context(viewport={"width": 1280, "height": 800}); _login(ada, S.base, "ada", "adapassword"); own = ada.request
    sheet = make("sheet")

    # Drive, opened while the server is busy: once with 503, once with no answer at all.
    if "drive" in CASES:
        for say in (503, 0):
            P = ada.new_page(); R.log.clear(); R.busy = say
            P.goto(R.base + "/?test", wait_until="commit"); ready(P)
            again = wait(lambda: len(tries("/api/info")) >= 3, 25)
            check(again, f"drive ({say}): the page asks again while the server is busy", R.times("/api/info"))
            P.wait_for_timeout(1000); shot(P, f"drive-busy-{say}"); R.busy = None
            got = wait(lambda: (state(P).get("home") or {}).get("files"), 40)
            check(got, f"drive ({say}): the files come by themselves", f"{len(got or [])} files")
            shot(P, f"drive-back-{say}"); P.close()

    # Public links in a private window.
    if "public" in CASES:
        for kind in ("sheet", "doc", "slides"):
            fid = make(kind)
            r = own.post(f"{S.base}/api/files/{fid}/sharing", data=json.dumps({"public": {"on": True, "no_download": True}}), headers={"content-type": "application/json"})
            token = ((r.json() or {}).get("public") or {}).get("token"); setup(token, "public link", r.status)
            anon = S.browser.new_context(viewport={"width": 1280, "height": 800}); P = anon.new_page(); R.log.clear(); R.busy = 503
            P.goto(f"{R.base}/api/public/{token}", wait_until="commit")
            setup(wait(lambda: R.times("/meta"), 120), f"public {kind}: the page started", R.log[-3:])
            wait(lambda: len(tries("/meta")) >= 3, 20); P.wait_for_timeout(700)
            n = len(R.times("/meta"))
            check(len(tries("/meta")) >= 3 and n <= 8, f"public {kind}: asked again, with pauses", R.times("/meta")); shot(P, f"public-{kind}-busy")
            R.busy = None
            got = wait(lambda: R.times("/content", 200), 40)
            P.wait_for_timeout(4000); shot(P, f"public-{kind}-back")
            check(got and P.evaluate("document.title") != "", f"public {kind}: the file comes by itself", P.evaluate("document.title"))
            k = len(R.times("/content")); P.wait_for_timeout(4000)
            check(len(R.times("/content")) == k, f"public {kind}: and is not asked for again after that", R.times("/content")); anon.close()

    # Two tabs of one spreadsheet; the server goes away as the first one joins.
    if "live" in CASES:
        def tab(ctx, base=R.base):
            p = ctx.new_page(); p.goto(f"{base}/?file={sheet}&test", wait_until="commit"); ready(p); return p
        for other in (None, "visited", "changed"):  # by somebody else, before this tab got in
            sheet = make("sheet"); n = f"live, {other} meanwhile" if other else "live"; R.log.clear(); R.trip = 503; P = a = tab(ada)
            setup(wait(lambda: len(R.times("/api/live", 503)) >= 1, 90), "the first tab tries to join", R.log[-5:])
            setup(state(a).get("fileId") == sheet, "the file is open")
            wait(lambda: len(R.times("/api/live")) >= 4, 25); P.wait_for_timeout(2500)
            check(state(a).get("live"), f"{n}: still wanted while the server is busy", R.times("/api/live"))
            types(a, "A3", "typed while busy")
            if other:
                P = d = tab(ada, S.base); setup(wait(lambda: state(d).get("fileId") == sheet, 20), "the other tab has the file", state(d).get("fileId"))
                wait(lambda: state(d).get("others") is not None and state(d).get("live"), 20); d.wait_for_timeout(2000)
                if other == "changed":
                    types(d, "C1", "somebody else"); saved = wait(lambda: b"somebody else" in in_file(sheet), 40, 1)
                    setup(saved, "somebody else's change is in the file", [cells(d), state(d).get("bar"), state(d).get("arrived")])
                d.close(); P = a
            R.busy = None
            check(wait(lambda: R.times("/api/live", 101), 75), f"{n}: the tab joins by itself", R.times("/api/live"))
            b = tab(ada); wait(lambda: len(R.times("/api/live", 101)) >= 2, 60); P.wait_for_timeout(1500)
            types(a, "A1", "from the first"); types(b, "B2", "from the second")
            # Somebody else changed the file before this tab ever got in: the server can't tell whether cells moved, so what
            # was typed is not put in, and the tab says what it was (as after other breaks).
            if other == "changed": check("typed while busy" in ((state(a).get("arrived") or {}).get("text") or ""), f"{n}: what is not put in is told", state(a).get("arrived"))
            want = {"A1": "from the first", "B2": "from the second", **({"C1": "somebody else"} if other == "changed" else {"A3": "typed while busy"})}
            def both(): return all({k: cells(p).get(k) for k in want} == want for p in (a, b))
            check(wait(both, 15), f"{n}: each tab shows what the other typed", [cells(a), cells(b)])
            if other != "changed": check(wait(lambda: b"typed while busy" in in_file(sheet), 40, 1), f"{n}: what was typed while busy is in the file")
            shot(a, f"live-first-{other}")
            a.close(); b.close()

    # The server answers, but has no live editing. The second time it first keeps the question who is signed in waiting.
    if "none" in CASES:
        for mute in (False, True):
            say = "none, slow answers" if mute else "none"
            sheet = make("sheet"); R.log.clear(); R.no_live = R.hold = True; P = c = tab(ada)
            setup(wait(lambda: R.times("/api/live"), 90), "the tab tries to join")
            types(c, "A2", "typed early"); R.mute = mute; R.hold = False
            if mute: wait(lambda: R.times("/api/info", -1), 10); c.wait_for_timeout(3000); R.mute = False
            check(wait(lambda: state(c).get("fileId") == sheet and state(c).get("live") is False, 60), f"{say}: the tab gives up on live editing", R.times("/api/live"))
            n = len(R.times("/api/live")); c.wait_for_timeout(6000)
            check(len(R.times("/api/live")) == n, f"{say}: and does not try again", n)
            types(c, "A1", "the usual way")
            check(wait(lambda: b"typed early" in (f := in_file(sheet)) and b"the usual way" in f, 40, 1), f"{say}: all that was typed is saved the usual way")
            c.close()
        R.no_live = False

    # A new spreadsheet, a row put in before it joined, the page left, and the person stays.
    if "new" in CASES:
        R.log.clear(); R.hold = True; P = e = ada.new_page(); e.on("dialog", lambda d: d.dismiss())
        e.goto(f"{R.base}/?folder=ada&test", wait_until="commit"); ready(e); wait(lambda: state(e).get("documents") is not None, 5)
        types(e, "A1", "row one"); types(e, "A2", "row two")
        setup(wait(lambda: R.times("/api/live"), 40), "new: the new spreadsheet tries to join", R.log[-5:])
        fid = state(e).get("fileId"); setup(fid, "new: it is on the server", state(e))
        run(e, "home.insertRows", rows="2:2"); e.wait_for_timeout(700)
        e.evaluate("() => { window.dispatchEvent(new Event('beforeunload', {cancelable: true})) }")
        check(wait(lambda: b"row two" in in_file(fid), 15, 0.5), "new: saved whole as the page is left")
        types(e, "B1", "after it"); R.hold = False
        check(wait(lambda: R.times("/api/live", 101), 75), "new: the tab joins", R.times("/api/live"))
        e.wait_for_timeout(3000); f = ada.new_page(); f.goto(f"{S.base}/?file={fid}&test", wait_until="commit"); ready(f)
        want = {"A1": "row one", "A3": "row two", "B1": "after it"}
        check(wait(lambda: cells(e) == want and cells(f) == want, 30), "new: the row is there once, and what was typed after the save too", [cells(e), cells(f)]); shot(e, "new-row")
print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
