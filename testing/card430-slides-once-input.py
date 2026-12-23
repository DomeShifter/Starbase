#!/usr/bin/env python3
"""Card 430: in Slides each of Ctrl+X, Ctrl+C, Ctrl+V, Shift+Delete and the menu's Cut and Copy happens once: on a slide in
the list, a shape, a picture, table cells and text. Exactly that goes; it is on the clipboard; Ctrl+V brings back one; one
Undo is enough. Real keyboard and mouse (xdotool): the browser sends the key press and its own cut, copy or paste.
Then: what a person copies between Ctrl+C on a slide and Ctrl+V (another tab, another window, the address bar, Share > Copy
link) is what goes in, once and alone. Playwright tells its pages that they always have the focus, so for these cases that is
switched off in Chromium, and the machine's own Firefox is used, driven by Marionette (its test mode for the focus off too).
Args: secure, http (both)   only=<part of a case's name>; the last cases are called "between ..."
Secure = http://localhost, which browsers treat like https. http = this machine's own address, where the page has no
clipboard of its own (checked).
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card430-slides-once-input.py [args]
Exit 1 on a FAIL, 3 when a case itself was broken."""
import base64, json, os, secrets, socket, subprocess, sys, tempfile, time
from urllib.parse import quote
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
A = sys.argv[1:]
ORIGINS = [a for a in ("secure", "http") if a in A] or ["secure", "http"]
ONLY = next((a[5:] for a in A if a.startswith("only=")), "")
THUMB1, THUMB2 = (130, 185), (130, 315)  # slides 1 and 2 in the list
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M/wHwAEBgIApD5fRAAAAABJRU5ErkJggg=="
NAMES = ["ONE", "TWO", "THREE"]
FAILS, INVALIDS, N = [], [], 0


class Invalid(Exception): pass


def xdo(*a): subprocess.run(["xdotool", *map(str, a)], check=True)


def keys(*k): xdo("key", "--delay", 60, *k); time.sleep(0.5)


def own_address():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try: s.connect(("10.255.255.255", 1)); return s.getsockname()[0]
    finally: s.close()


def check(ok, what, d=""):
    global N
    N += 1; print(("PASS " if ok else "FAIL ") + what + " | " + str(d)[:300], flush=True)
    if not ok: FAILS.append(what)


def cases(s, p, state, run, click, menu, clipboard, put_old, tag):
    """A new deck of three slides each time; the slide is clicked in the list with the mouse."""
    def slides():
        """The titles in the deck, in order."""
        got = []
        for i in range(state()["slides"]):
            run("slide.go", index=i); dump = state()["shapeDump"]; got.append(next((n for n in NAMES if n in dump), "?"))
        return got

    def deck():
        old = state()["slides"]
        for k, n in enumerate(NAMES): run("slide.new", at=old + k); run("slide.go", index=old + k); run("insert.textBox", rect=[100, 300, 300, 40], text=n)
        run("slide.selectSlides", indices=list(range(old))); run("slide.delete"); got = slides()
        if got != NAMES: raise Invalid(f"the deck is {got}")
        run("slide.go", index=0); time.sleep(0.5); click(*THUMB1)

    def add(kind):
        if kind == "shape": run("shape.insert", preset="star5", rect=[300, 60, 100, 60])
        else: run("insert.picture", name="p.png", data=PNG, rect=[300, 60, 100, 60])
        time.sleep(0.6)

    def has(): t = state(); return (t["slides"], t["shapeCount"])

    def on_clipboard(what, want):
        got = clipboard(); check(got in want, f"{tag}: {what}: on the clipboard", repr(got))

    shot = lambda n: p.screenshot(path=os.path.join(s.shots, f"{tag}-{n}.png".replace(" ", "-").replace(":", "")))
    press = {"Ctrl+X": lambda: keys("ctrl+x"), "Shift+Delete": lambda: keys("shift+Delete"), "menu Cut": lambda: menu("Cut")}
    # What stands for a thing without text; nothing at all after the menu's Cut.
    MARK = ("\u2060", "")

    def slide(way):
        deck(); click(*THUMB2)
        if state()["current"] != 1: shot("thumb"); raise Invalid(f"slide 2 was not clicked: {state()['current']}")
        put_old(); shot(f"slide-{way}-before"); press[way](); time.sleep(0.8); shot(f"slide-{way}-after"); got = slides()
        check(got == ["ONE", "THREE"], f"{tag}: {way} on slide 2 of 3 takes only that slide", got); on_clipboard(f"{way} on a slide", MARK)
        run("slide.go", index=0); click(*THUMB1); keys("ctrl+v"); time.sleep(0.8); got = slides()
        check(got == NAMES, f"{tag}: Ctrl+V after {way} brings the slide back, once", got)
        deck(); click(*THUMB2); press[way](); time.sleep(0.5); keys("ctrl+z"); time.sleep(0.5); got = slides()
        check(got == NAMES, f"{tag}: one Undo after {way} on a slide", got)

    def thing(kind, way):
        """A shape or a picture on slide 1."""
        deck(); add(kind); n = has()[1]; put_old(); press[way](); time.sleep(0.8); shot(f"{kind}-{way}-after"); now = has()
        check(now == (3, n - 1), f"{tag}: {way} on a {kind} takes only the {kind}", f"slides, things {now}, before (3, {n})"); on_clipboard(f"{way} on a {kind}", MARK)
        keys("ctrl+v"); time.sleep(0.8); now = has(); check(now == (3, n), f"{tag}: Ctrl+V after {way} brings the {kind} back, once", now)
        deck(); add(kind); press[way](); time.sleep(0.5); keys("ctrl+z"); time.sleep(0.5); now = has(); check(now == (3, n), f"{tag}: one Undo after {way} on a {kind}", now)

    def cells(way):
        deck(); i = (run("insert.table", rows=2, cols=2, rect=[100, 60, 500, 90]) or {}).get("id")
        for k, w in enumerate(["aa", "bb", "cc", "dd"]): run("text.edit", **({"id": i} if i else {}), cell=[k // 2, k % 2]); run("text.insert", text=w)
        run("text.exit"); run("table.selectCells", **{"from": [0, 0], "to": [0, 1]}); time.sleep(0.4)
        put_old(); press[way](); time.sleep(0.8); shot(f"cells-{way}-after"); now = state(); dump = now["shapeDump"]
        check(now["slides"] == 3 and '"aa"' not in dump and '"dd"' in dump, f"{tag}: {way} on table cells empties only them", f"slides {now['slides']}")
        on_clipboard(f"{way} on table cells", ("aa\tbb",)); keys("ctrl+z"); time.sleep(0.5); dump = state()["shapeDump"]
        check('"aa"' in dump and '"bb"' in dump, f"{tag}: one Undo after {way} on table cells")

    def text(way):
        """Text in a text box: cut and pasted back in the same place."""
        deck(); i = run("insert.textBox", rect=[100, 60, 500, 60], text="word")["id"]; run("text.edit", id=i); run("text.selectAll"); time.sleep(0.4)
        get = lambda: run("text.get", id=i)["text"].strip()
        put_old(); press[way](); time.sleep(0.6); check(get() == "", f"{tag}: {way} takes the text", get()); on_clipboard(f"{way} on text", ("word",))
        keys("ctrl+v"); time.sleep(0.6); check(get() == "word", f"{tag}: Ctrl+V after {way} brings the text back, once", get())
        keys("ctrl+z"); keys("ctrl+z"); check(get() == "word", f"{tag}: one Undo for the paste and one for {way} on text", get())

    def twice(kind):
        deck()
        if kind != "slide": add(kind)
        k = 0 if kind == "slide" else 1; before = has()[k]; put_old(); keys("ctrl+c"); keys("ctrl+v"); time.sleep(0.8); now = has()[k]
        check(now == before + 1, f"{tag}: Ctrl+C, Ctrl+V of a {kind} gives one more", f"{before} -> {now}")
        check("OLD" not in state()["shapeDump"], f"{tag}: Ctrl+C, Ctrl+V of a {kind} brings no older text")
        keys("ctrl+z"); time.sleep(0.5); now = has()[k]; check(now == before, f"{tag}: one Undo after Ctrl+V of a {kind}", now)

    def copy_menu(kind):
        deck(); add(kind); n = has()[1]; put_old(); menu("Copy"); time.sleep(0.5); keys("ctrl+v"); time.sleep(0.8); now = has()
        check(now == (3, n + 1), f"{tag}: menu Copy, Ctrl+V of a {kind} gives one more", f"{n} -> {now[1]}")

    def paste_menu():
        deck(); add("shape"); n = has()[1]; keys("ctrl+c"); menu("Paste"); time.sleep(0.8); now = has()
        check(now == (3, n + 1), f"{tag}: Ctrl+C, menu Paste of a shape gives one more", f"{n} -> {now[1]}")

    jobs = [(f"slide {w}", lambda w=w: slide(w)) for w in press] + [(f"{k} {w}", lambda k=k, w=w: thing(k, w)) for k in ("shape", "picture") for w in press]
    jobs += [(f"{k} {w}", lambda f=f, w=w: f(w)) for k, f in (("cells", cells), ("text", text)) for w in press]
    jobs += [(f"twice {k}", lambda k=k: twice(k)) for k in ("slide", "shape", "picture")] + [(f"menu copy {k}", lambda k=k: copy_menu(k)) for k in ("shape", "picture")]
    jobs += [("menu paste", paste_menu)]
    for name, job in jobs:
        if ONLY not in name: continue
        try: job()
        except Invalid as e: INVALIDS.append(f"{tag} {name}"); shot(f"invalid-{name}"); print(f"INVALID: {tag} {name}: {e}", flush=True)


class Chrome:
    """Playwright's Chromium that tells its page the truth about the focus."""
    def __init__(self, s, url):
        self.p = s.page; self.p.goto(url)
        s.ctx.new_cdp_session(self.p).send("Emulation.setFocusEmulationEnabled", {"enabled": False})

    def js(self, body): return self.p.evaluate(f"async () => {{ {body} }}")
    def shot(self, path): self.p.screenshot(path=path)
    def end(self): pass


class Firefox:
    """The machine's own Firefox, over Marionette (length:json on a socket)."""
    PREFS = {"marionette.port": 2899, "remote.prefs.recommended": False, "focusmanager.testmode": False, "browser.shell.checkDefaultBrowser": False, "browser.aboutwelcome.enabled": False,
             "datareporting.policy.dataSubmissionEnabled": False, "browser.startup.homepage_override.mstone": "ignore", "webgl.force-enabled": True, "dom.security.https_first": False}

    def __init__(self, s, url):
        s.page.close(); home = tempfile.mkdtemp(); self.n = 0
        with open(home + "/user.js", "w") as f: f.writelines(f"user_pref({json.dumps(k)}, {json.dumps(v)});\n" for k, v in self.PREFS.items())
        self.proc = subprocess.Popen(["firefox", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", home, "--width", "1300", "--height", "1000"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(80):
            try: self.c = socket.create_connection(("127.0.0.1", 2899), 90); break
            except OSError: time.sleep(0.5)
        else: raise Invalid("Firefox does not answer")
        self.read(); self.cmd("WebDriver:NewSession", {"capabilities": {"alwaysMatch": {}}}); self.cmd("WebDriver:SetTimeouts", {"script": 60000, "pageLoad": 60000})
        self.cmd("WebDriver:Navigate", {"url": url.split("/slides/")[0] + "/"})
        got = self.js("return (await fetch('/api/login', {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({username: 'ada', password: 'adapassword'})})).status")
        if got != 200: raise Invalid(f"signing in: {got}")
        self.cmd("WebDriver:Navigate", {"url": url})

    def read(self):
        n, d = b"", b""
        while not n.endswith(b":"): n += self.c.recv(1)
        while len(d) < int(n[:-1]): d += self.c.recv(int(n[:-1]) - len(d))
        return json.loads(d)

    def cmd(self, name, a):
        self.n += 1; m = json.dumps([0, self.n, name, a]); self.c.sendall(f"{len(m.encode())}:{m}".encode()); r = self.read()
        if r[2]: raise Invalid(f"{name}: {str(r[2])[:300]}")
        return r[3]

    def js(self, body):
        return self.cmd("WebDriver:ExecuteAsyncScript", {"script": f"const done = arguments[0]; (async () => {{ {body} }})().then((v) => done(v === undefined ? null : v), (e) => done('ERR ' + e));", "args": [], "sandbox": None})["value"]

    def shot(self, path):
        with open(path, "wb") as f: f.write(base64.b64decode(self.cmd("WebDriver:TakeScreenshot", {"full": False})["value"]))

    def end(self): self.proc.terminate(); self.proc.wait(20)


def between(origin):
    """Ctrl+C on a shape, then a newer copy made the way a person does it, then Ctrl+V on the slide."""
    jobs = ["nothing", "another tab", "another window", "the address bar", "Share, Copy link"]; jobs = [j for j in jobs if ONLY in f"between {j}"]
    if not jobs: return
    b = os.environ.get("SBK_BROWSER") or "chromium"; tag = f"{b} {origin}"; out = lambda *a: subprocess.run(["xdotool", *map(str, a)], capture_output=True, text=True).stdout.strip()
    base = os.environ["SBK_BASE"] = SECURE if origin == "secure" else SECURE.replace("localhost", own_address())
    with session(browser=b, verify_theme=False) as s:
        r = s.ctx.request.post(base + f"/api/new?kind=slides&name={quote(s.unique('c430b'))}&folder=&token=r{secrets.token_hex(5)}")
        if not r.ok: raise Invalid(f"new file: {r.status} {r.text()[:200]}")
        fid = r.json()["id"]; w = (Firefox if b == "firefox" else Chrome)(s, f"{base}/slides/?file={fid}&test")
        try:
            for _ in range(60):
                time.sleep(1)
                if w.js("return !!window.starslides"): break
            time.sleep(4); w.js("window.__blur = 0; addEventListener('blur', (e) => { if (e.target === window) window.__blur++; }, true)")
            if w.js("return isSecureContext") != (origin == "secure"): raise Invalid("secure page or not")
            js = lambda e: json.loads(w.js(f"return await starslides.wait(starslides.{e})")); state = lambda: js("state()")["ok"]
            run = lambda cmd, **a: js(f"run({json.dumps(cmd)},{json.dumps(a)})"); me = out("search", "--onlyvisible", "--name", "Starbase Slides").split()[-1]

            def front(): out("windowraise", me, "windowfocus", me); time.sleep(0.6)

            def click(x, y):
                at = w.js(f"return window.mozInnerScreenX !== undefined ? [Math.round(mozInnerScreenX + {x}), Math.round(mozInnerScreenY + {y})] : [Math.round(screenX + (outerWidth - innerWidth) / 2 + {x}), Math.round(screenY + outerHeight - innerHeight + {y})]")
                xdo("mousemove", *at, "click", 1); time.sleep(0.8)

            def target(name):
                t = state()["targets"].get(name)
                if not t: raise Invalid(f"no {name}: {sorted(state()['targets'])[:60]}")
                click(t[0] + t[2] / 2, t[1] + t[3] / 2) if len(t) == 4 else click(*t)

            def link():
                """Share's Copy link, pressed once the window has its size (it grows when the server answered)."""
                at, was = state()["targets"].get("share: copy link"), None
                while at != was or not at: time.sleep(0.7); at, was = state()["targets"].get("share: copy link"), at
                target("share: copy link"); says = "Copied" in state()["targets"]; w.shot(os.path.join(s.shots, f"{tag}-link.png".replace(" ", "-")))
                if not says: raise Invalid("the Share window does not say Copied")
                keys("Escape")

            def copy(where):
                if where == "another tab": keys("ctrl+t"); time.sleep(0.6); keys(*"tabtext"); keys("ctrl+a", "ctrl+c"); keys("ctrl+w"); time.sleep(0.6); return "tabtext"
                if where == "the address bar": keys("ctrl+l"); keys("ctrl+a", "ctrl+c"); return "file=" + fid
                if where == "Share, Copy link": target("Share"); time.sleep(1.5); link(); return "file=" + fid
                if where == "nothing": return None
                o = s.browser.browser_type.launch(headless=False); others.append(o); q = o.new_page(); q.set_content("<title>other-window</title><textarea id=t>wintext</textarea>"); time.sleep(1.5)
                out("windowfocus", out("search", "--onlyvisible", "--name", "other-window").split()[-1]); time.sleep(0.6); q.click("#t"); keys("ctrl+a", "ctrl+c"); front(); return "wintext"  # stays open: on Linux the clipboard goes with its program

            others = []
            for job in jobs:
                try:
                    front(); run("edit.selectAll"); run("edit.delete"); click(*THUMB1); run("shape.insert", preset="star5", rect=[300, 60, 100, 60]); time.sleep(0.5)
                    if state()["shapeDump"].count('"star5"') != 1: raise Invalid("the shape is not on the slide")
                    keys("ctrl+c"); w.js("window.__blur = 0")
                    want = copy(job); blur = w.js("return window.__blur"); click(*THUMB1); n = state()
                    if n["shapeDump"].count('"star5"') != 1: raise Invalid("the shape is gone before Ctrl+V")
                    keys("ctrl+v"); time.sleep(1); now = state(); w.shot(os.path.join(s.shots, f"{tag}-between-{job}.png".replace(" ", "-").replace(",", "")))
                    if job in ("another tab", "another window", "the address bar") and not blur: raise Invalid("the page never lost the focus: this is not what a person does")
                    stars, was = now["shapeDump"].count('"star5"'), n["shapeDump"].count('"star5"'); texts = now["shapeDump"].count(want) if want else 0
                    good = (now["slides"], now["shapeCount"]) == (n["slides"], n["shapeCount"] + 1) and (stars, texts) == ((was, 1) if want else (was + 1, 0))
                    check(good, f"{tag}: Ctrl+C on a shape, then a copy in {job}, then Ctrl+V: the newest goes in, once and alone", f"things {n['shapeCount']} -> {now['shapeCount']}, shapes {was} -> {stars}, the newer text {texts} times")
                except Invalid as e: INVALIDS.append(f"{tag} between {job}"); print(f"INVALID: {tag} between {job}: {e}", flush=True)
                finally:
                    while others: others.pop().close()
        finally: w.end()


def main(origin):
    b = os.environ.get("SBK_BROWSER") or "chromium"
    base = os.environ["SBK_BASE"] = SECURE if origin == "secure" else SECURE.replace("localhost", own_address())
    with session(browser=b, verify_theme=False) as s:
        c, p = s.ctx, s.page
        reader = c.new_page(); reader.set_content("<textarea id=t style='width:90vw;height:80vh'></textarea>"); p.bring_to_front()
        js = lambda e: json.loads(p.evaluate(f"async () => await starslides.wait(starslides.{e})"))
        state = lambda: js("state()").get("ok") or {}

        def run(cmd, **a):
            r = js(f"run({json.dumps(cmd)},{json.dumps(a)})")
            if "err" in r: raise Invalid(f"{cmd}: {r}")
            return r.get("ok")

        def click(x, y):
            at = p.evaluate("""([x, y]) => window.mozInnerScreenX !== undefined ? [Math.round(mozInnerScreenX + x), Math.round(mozInnerScreenY + y)]
                : [Math.round(screenX + (outerWidth - innerWidth) / 2 + x), Math.round(screenY + outerHeight - innerHeight + y)]""", [x, y])
            xdo("mousemove", *at, "click", 1); time.sleep(0.6)

        def menu(entry):
            for n in ("Edit", entry):
                end = time.time() + 6; t = {}
                while not (q := t.get(f"menu:{n}") or t.get(f"item:{n}")):
                    if time.time() > end: raise Invalid(f"no {n} in the menu: {sorted(t)[:60]}")
                    time.sleep(0.2); t = state().get("targets") or {}
                click(q[0] + q[2] / 2, q[1] + q[3] / 2) if len(q) == 4 else click(*q)

        def put_old():
            """Another page's text on the clipboard."""
            reader.bring_to_front(); reader.click("#t"); reader.fill("#t", "OLD"); keys("ctrl+a", "ctrl+c"); p.bring_to_front(); time.sleep(0.4)

        def clipboard():
            reader.bring_to_front(); reader.click("#t"); reader.fill("#t", ""); keys("ctrl+v"); got = reader.input_value("#t"); p.bring_to_front(); time.sleep(0.4)
            return got.strip(" \r\n")

        r = c.request.post(base + f"/api/new?kind=slides&name={quote(s.unique('c430d'))}&folder=&token=r{secrets.token_hex(5)}")
        if not r.ok: raise Invalid(f"new file: {r.status} {r.text()[:200]}")
        s.goto(f"/slides/?file={r.json()['id']}&test", page=p); time.sleep(5)
        secure = p.evaluate("[isSecureContext, !!navigator.clipboard]")
        if secure != [origin == "secure"] * 2: raise Invalid(f"secure page and clipboard: {secure} on {origin}")
        put_old()
        if clipboard() != "OLD": raise Invalid("the reading page does not read the clipboard")
        cases(s, p, state, run, click, menu, clipboard, put_old, f"{b} {origin}")


SECURE = os.environ.get("SBK_BASE", "http://localhost:3099")
for origin in ORIGINS:
    for part in (main, between):
        try: part(origin)
        except Exception as e: INVALIDS.append(f"{origin} {part.__name__}"); print(f"INVALID: {origin} {part.__name__}: {type(e).__name__} {str(e)[:600]}", flush=True)
print(f"DONE checks {N} fails: {FAILS} invalid: {INVALIDS}", flush=True)
sys.exit(1 if FAILS else 3 if INVALIDS or not N else 0)
