#!/usr/bin/env python3
"""Card 518 real-browser check: a person's own settings on a page that was opened while the server restarts or is busy.
The page reaches the test server through a small relay in this script, as in card518-server-busy-input.py. Drive, a spreadsheet
and a document, each in a browser that doesn't know the settings yet: the server answers 503, then nothing at all, then well; the
settings show by themselves. A setting chosen while an answer is on its way or the server is busy stays, also after the page
was closed.
Run: SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card518-settings-input.py
With "drive", "sheets" or "docs" after it only those run. Exit 1 on any FAIL, 3 when the set-up fails."""
import json, os, re, secrets, socket, sys, threading, time
from urllib.parse import urlparse
from starbase_browser import DARK_MAX, _login, chrome_luminance, session

BR = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []
CASES = sys.argv[1:] or ["drive", "sheets", "docs"]


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"{BR} {what} | {str(d)[:400]}", flush=True)
    if not ok: FAILS.append(what)
    return ok


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup:", what, str(d)[:300], flush=True); sys.exit(3)


class Relay:
    """One request for each connection. `busy`: None, 503, or 0 (closed without an answer). `mute`: every question whose
    path starts with this is kept waiting without an answer for as long as the page waits. `hold`: the answers to api/info wait
    here, as the server gave them, until it is set."""

    def __init__(self, base):
        u = urlparse(base); self.target = (u.hostname, u.port or 80)
        self.busy, self.mute, self.hold, self.held, self.log, self.t0 = None, None, None, 0, [], time.time()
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
            api = path.startswith("/api/")
            if self.mute and path.startswith(self.mute):
                self.log.append((time.time() - self.t0, path, -1)); c.settimeout(None)  # only the page ends this
                try: c.recv(1)
                except OSError: pass
                return
            if api and self.busy is not None:
                self.log.append((time.time() - self.t0, path, self.busy))
                if self.busy: c.sendall(b"HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/html\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy")
                return
            up = socket.create_connection(self.target, timeout=10); up.settimeout(None); hold = self.hold if path.startswith("/api/info") else None
            if b"upgrade: websocket" not in head.lower(): head = re.sub(rb"(?i)\r\n(connection|keep-alive):[^\r]*", b"", head) + b"\r\nConnection: close"
            up.sendall(head + b"\r\n\r\n" + body)

            def on():
                try:
                    while (x := c.recv(65536)): up.sendall(x)
                except OSError: pass
            threading.Thread(target=on, daemon=True).start(); first = True
            while (x := up.recv(65536)):
                if first: self.log.append((time.time() - self.t0, path, int(x.split(b" ", 2)[1]))); first = False
                if hold: self.held += 1; hold.wait(30); hold = None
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


def ask(p, what): return json.loads(p.evaluate("async () => { const h = window.starsheets || window.stardocs; return await h.wait(%s) }" % what))
def state(p): return ask(p, "h.state()").get("ok") or {}
def settings(p): return state(p).get("settings") or {}
def value(p, name): return (settings(p).get("values") or {}).get(name)
def choose(p, name, v): return "ok" in ask(p, "h.run('settings:set', %s)" % json.dumps({"name": name, "value": v}))
def account(name): return ((own.get(f"{S.base}/api/me/settings").json().get("settings") or {}).get(name) or {}).get("v")


def on_account(**values):
    t = int(time.time() * 1000)
    r = own.post(f"{S.base}/api/me/settings", data=json.dumps({"for": "ada", "changes": {n: {"v": v, "t": t} for n, v in values.items()}}), headers={"content-type": "application/json"})
    setup(r.ok and all(account(n) == v for n, v in values.items()), "the account's settings", r.status)


def refocus(p):
    """The focus goes to another field and back: Docs takes it back at once when nothing else has it."""
    p.evaluate("() => { const f = document.createElement('input'); f.id = 'away'; f.style = 'position:fixed;bottom:0;right:0'; document.body.append(f); f.focus(); }")
    p.wait_for_timeout(1500); p.evaluate("() => { document.querySelector('canvas').focus(); document.getElementById('away').remove(); }")


def shot(p, name): f = os.path.join(S.shots, f"card518-{BR}-{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)


def make(kind):
    r = own.post(f"{S.base}/api/new?kind={kind}&name={S.unique('c518' + kind)}&folder=&token=t{secrets.token_hex(5)}")
    setup(r.ok, f"make a {kind}", r.status); return r.json()["id"]


def ready(p): p.wait_for_function("!!(window.starsheets || window.stardocs)", timeout=180_000)


with session(browser=BR, verify_theme=False) as S:
    R = Relay(S.base)
    ada = S.browser.new_context(viewport={"width": 1280, "height": 800}); _login(ada, S.base, "ada", "adapassword"); own = ada.request

    # A person's own settings, on a browser that doesn't know them yet.
    for app, url in (("drive", "/?test"), ("sheets", f"/?file={make('sheet')}&test"), ("docs", "/docs/?test")):
        if app not in CASES: continue
        on_account(scheme="dark", compact=False)
        c = S.browser.new_context(viewport={"width": 1280, "height": 800}); _login(c, S.base, "ada", "adapassword")
        P = c.new_page(); R.log.clear(); R.busy = 503
        P.goto(R.base + url, wait_until="commit"); ready(P); P.evaluate("window.sameLoad = true")
        check(wait(lambda: len(tries("/api/info")) >= 3, 25), f"{app}: who is signed in is asked again while the server is busy", R.times("/api/info"))
        before = chrome_luminance(P); setup(before > DARK_MAX and not settings(P), f"{app}: starts without the settings", [before, settings(P)])
        R.mute = "/api/"; R.busy = None
        def given_up(): t = R.times("/api/info", -1); return t and t[-1] - t[0] >= 9
        check(wait(given_up, 60), f"{app}: a question without an answer is given up and asked again", R.times("/api/info", -1))
        check(not settings(P), f"{app}: no answer is not taken for one", settings(P)); R.mute = None
        check(wait(lambda: value(P, "scheme") == "dark", 40), f"{app}: the person's own setting arrives by itself", settings(P))
        check(wait(lambda: chrome_luminance(P) <= DARK_MAX, 15) and P.evaluate("window.sameLoad === true"), f"{app}: and shows, without a reload", [before, chrome_luminance(P)])
        shot(P, f"settings-{app}")

        # Chosen while the answer to an earlier question is still on its way.
        R.hold, R.held = threading.Event(), 0
        for _ in range(4):
            refocus(P)
            if wait(lambda: R.held, 5): break
        setup(R.held, f"{app}: asked again when the page is looked at again", R.times("/api/info"))
        check(choose(P, "compact", True), f"{app}: a setting can be chosen meanwhile"); R.hold.set(); R.hold = None
        # The page is not touched or looked at until the save is there: an idle page must save by itself too.
        check(wait(lambda: account("compact") is True, 20), f"{app}: it reaches the account after the late answer", settings(P))
        check(value(P, "compact") is True and wait(lambda: settings(P).get("pending") == [], 15), f"{app}: and stays on the page", settings(P))

        # Chosen while the server is busy, and the page closed before it could be saved.
        R.busy = 503
        check(choose(P, "compact", False), f"{app}: a setting can be chosen while the server is busy")
        P.wait_for_timeout(2500); setup(settings(P).get("pending") == ["compact"] and account("compact") is True, f"{app}: not saved yet", settings(P))
        P.close(); P = c.new_page(); R.log.clear()
        P.goto(R.base + url, wait_until="commit"); ready(P); wait(lambda: len(tries("/api/info")) >= 2, 25); R.busy = None
        check(wait(lambda: account("compact") is False, 45), f"{app}: opened again, the choice reaches the account", settings(P))
        check(value(P, "compact") is False and value(P, "scheme") == "dark", f"{app}: and the page has it, with the rest", settings(P)); c.close()

print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
