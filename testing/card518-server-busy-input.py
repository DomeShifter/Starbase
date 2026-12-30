#!/usr/bin/env python3
"""Card 518 real-browser check: pages opened while the server is starting or busy come up by themselves once it answers.
The page reaches the test server through a small relay in this script, which answers 503 (or closes the connection without an
answer) to everything under /api/ while `busy` is on. Pages themselves still load, as from a proxy or the browser's own copy.
  drive   Drive is opened while the server is busy: a quiet line, then the files, without a reload; the same when the server keeps
          every question waiting: only the page's own time limit brings the next one
  public  a public link of a spreadsheet, a document and a presentation in a private window: the file comes by itself
Run: SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card518-server-busy-input.py
With the word "public" after it only that runs. Exit 1 on any FAIL, 3 when the set-up fails."""
import json, os, re, secrets, socket, sys, threading, time
from urllib.parse import urlparse
from starbase_browser import session, _login

BR = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []
CASES = sys.argv[1:] or ["drive", "public"]
PAGE = re.compile(r"^/api/public/[^/]+$")  # the link itself: it only sends the browser on to the page


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"{BR} {what} | {str(d)[:400]}", flush=True)
    if not ok: FAILS.append(what)
    return ok


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup:", what, str(d)[:300], flush=True); sys.exit(3)


class Relay:
    """One request for each connection. `busy`: None, 503, or 0 (closed without an answer). `mute`: api/info is kept waiting
    without an answer for as long as the page waits."""

    def __init__(self, base):
        u = urlparse(base); self.target = (u.hostname, u.port or 80)
        self.busy, self.mute, self.log, self.t0 = None, False, [], time.time()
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
            api = path.startswith("/api/") and not PAGE.match(path)
            if self.mute and path.startswith("/api/info"):
                self.log.append((time.time() - self.t0, path, -1)); c.settimeout(None)  # only the page ends this
                try: c.recv(1)
                except OSError: pass
                return
            if api and self.busy is not None:
                self.log.append((time.time() - self.t0, path, self.busy))
                if self.busy: c.sendall(b"HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/html\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy")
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
def shot(p, name): f = os.path.join(S.shots, f"card518-{BR}-{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)


def make(kind):
    r = own.post(f"{S.base}/api/new?kind={kind}&name={S.unique('c518' + kind)}&folder=&token=t{secrets.token_hex(5)}")
    setup(r.ok, f"make a {kind}", r.status); return r.json()["id"]


def ready(p): p.wait_for_function("!!window.starsheets", timeout=180_000)


with session(browser=BR, verify_theme=False) as S:
    R = Relay(S.base)
    ada = S.browser.new_context(viewport={"width": 1280, "height": 800}); _login(ada, S.base, "ada", "adapassword"); own = ada.request
    make("sheet")  # so that Drive has something to show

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
        P = ada.new_page(); R.log.clear(); R.mute = True
        P.goto(R.base + "/?test", wait_until="commit"); ready(P)
        def again(): t = R.times("/api/info", -1); return t and t[-1] - t[0] >= 8
        check(wait(again, 30), "drive (slow): a question without an answer is given up and asked again", R.times("/api/info", -1)); R.mute = False
        check(wait(lambda: (state(P).get("home") or {}).get("files"), 40), "drive (slow): the files come by themselves"); P.close()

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

print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
