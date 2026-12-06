#!/usr/bin/env python3
# Last updated: 2026-11-30T16:52:26Z
"""starbase_ui: ONE shared, self-tested click-test library for Starbase UIs (Drive/Sheets/Docs/Slides/Photos).

WHY: four scripts (input-test.py, photos-input.py, docs-suggest-input.py, docs-suggest-delete.py) each re-invented
click mechanics and feature helpers kept re-fixing the same things. Import this instead; do not patch mechanics locally.
Runs on CT105 (Xvfb + /opt/pw Playwright, headed browsers). Scripts ship themselves AND this file: see ship_and_run().

LESSONS BAKED IN (2026-11-26):
 - egui canvas: clicks go through xdotool on the REAL X display (click_xy/right_click_xy/click_text). Playwright
   pg.mouse.click did NOT trigger the file picker.
 - Firefox: the rfd picker never delivers files. The app uses its own hidden <input type=file> (ids like
   starbase_photo_upload), created and clicked inside the user's click: so upload() clicks the real button with xdotool
   and answers the chooser with Playwright's expect_file_chooser.
 - Signed in = GET api/users is 200 AND the login form (#ss_username) is hidden. There is no /api/me.
   window.starsheets exists behind the login form, so it proves nothing.
 - goto uses wait_until="commit" then waits for the app-ready hook (window.starsheets / stardocs / starslides).
 - Snapshot keys can be None or missing after undo/save: snapshot() returns dicts, use dig(d, "a","b") to read safely.
 - Phone mode = 390x844 viewport (window stays 1300x900 at 0,0; chromium screenX lies there, fixed offset 4,85).
 - TOTP: code from the secret, avoid the last ~2 s of a 30 s step (sleep into the next one), retry once.
 - localhost is a secure context: the page is opened via a local TCP forward to the test server.

USAGE (on CT105, inside xvfb-run):
    from starbase_ui import Session
    with Session("firefox", phone=False, testn=406) as s:        # or base="http://host:port"
        s.sign_in("ada")                                          # ada/adapassword, bob/bobspassword
        s.open("drive", tab="photos")                             # app: drive|docs|slides; tab -> run("home:<tab>",{"on":True})
        st = s.snapshot("home.photos")                            # hook state() (dict) or dotted sub-path (None if missing)
        s.hook("home:photos:enable"); s.wait_text("Upload")       # hook run / DOM text wait
        s.click_text("upload")                                    # hook target label (egui) else DOM text, via xdotool
        s.click_xy(x, y); s.right_click_xy(x, y); s.upload([paths], target="upload"); s.shot("name")
Local launch: starbase_ui.ship_and_run(__file__, argv, rd="/tmp/x", pyname="p.py") ships script + this lib to CT105.
Self-test (from anywhere):  starbase_ui.py --selftest [--testn 406]   (needs `TESTN=406 starsheets-testserver.sh up` first)
"""
import base64, hashlib, hmac, json, os, shlex, socket, struct, subprocess, sys, threading, time, urllib.parse

HOST = "root@192.168.178.12"; CT = 105
HERE = os.path.dirname(os.path.abspath(__file__))
HOOKS = ("starsheets", "stardocs", "starslides")
APP_URL = {"drive": "/?test", "sheets": "/?new=1&test", "docs": "/docs/?new=1&test", "slides": "/slides/?new=1&test"}
USERS = {"ada": "adapassword", "bob": "bobspassword"}
PROD_BASE = "http://192.168.178.100:3006"
PROD_USER = [None]  # first user name a test signs in as, under STARBASE_PROD


# ------------------------------------------------------------ local side: shipping to CT105
def ct(cmd, **kw):
    return subprocess.run(["ssh", HOST, f"pct exec {CT} -- bash -c {shlex.quote(cmd)}"], **kw)


def ship_and_run(script, argv, rd, pyname="p.py", extra=None, env="", shots_to=None, shots_dir="shots"):
    """Copy `script` (as rd/pyname) + this library (+ extra {name: bytes}) to CT105, run under xvfb with --remote,
    pull rd/shots_dir back into shots_to (a local dir), return the exit code."""
    ct(f"mkdir -p {rd}/{shots_dir} && cat > {rd}/{pyname}", input=open(script, "rb").read(), check=True)
    ct(f"cat > {rd}/starbase_ui.py", input=open(os.path.join(HERE, "starbase_ui.py"), "rb").read(), check=True)
    for n, b in (extra or {}).items(): ct(f"cat > {rd}/{n}", input=b, check=True)
    args = " ".join(shlex.quote(x) for x in argv)
    # exported up front (2026-11-29): as an assignment prefix they were lost when a script's own env started with a
    # statement (e.g. "set -o pipefail &&"), so a "prod" check silently ran against a test server.
    # The password goes through a 0600 file, never the command line (it showed in ps on CT105).
    exports = ""
    if os.environ.get("STARBASE_THEME"): exports += f"export STARBASE_THEME={shlex.quote(os.environ['STARBASE_THEME'])}; "
    if os.environ.get("STARBASE_CHROME"): exports += "export STARBASE_CHROME=1; "
    if os.environ.get("STARBASE_PROD"):
        ct(f"umask 077; cat > {rd}/.cpw", input=os.environ["CPW"].encode(), check=True)
        exports += f'export STARBASE_PROD=1 CPW="$(cat {rd}/.cpw)"; rm -f {rd}/.cpw; '
    r = ct(f"set -o pipefail; {exports}cd {rd} && {env} xvfb-run -a -s '-screen 0 1600x1000x24' /opt/pw/bin/python -u {pyname} --remote {args} 2>&1 "
           f"| {{ grep -v 'Gtk-WARNING\\|fallback .C. locale' || true; }}")
    if shots_to:
        os.makedirs(shots_to, exist_ok=True)
        ct(f"cd {rd}/{shots_dir} && tar c .", stdout=open(shots_to + "/s.tar", "wb")); subprocess.run(["tar", "xf", shots_to + "/s.tar", "-C", shots_to])
    return r.returncode


# ------------------------------------------------------------ helpers
def dig(d, *keys, default=None):
    """Safe nested read: dig(snap, 'home', 'photos', 'count') -> None-safe (keys can be None/missing after undo/save)."""
    for k in keys:
        if isinstance(d, dict): d = d.get(k)
        elif isinstance(d, list) and isinstance(k, int) and -len(d) <= k < len(d): d = d[k]
        else: return default
        if d is None: return default
    return d


def totp(secret, now=None):
    """6-digit code for a base32 secret. If <2 s remain in the 30 s step, sleep into the next one (unless `now` given)."""
    if now is None:
        left = 30 - time.time() % 30
        if left < 2.2: time.sleep(left + 0.3)
        now = time.time()
    k = base64.b32decode(secret.replace(" ", "").upper() + "=" * (-len(secret.replace(" ", "")) % 8))
    h = hmac.new(k, struct.pack(">Q", int(now // 30)), hashlib.sha1).digest()
    o = h[19] & 15
    return "%06d" % ((struct.unpack(">I", h[o:o + 4])[0] & 0x7fffffff) % 1000000)


def forward(target):
    """Local TCP forward 127.0.0.1:<port> -> target, so the page is on localhost (a secure context). Returns the port."""
    srv = socket.socket(); srv.bind(("127.0.0.1", 0)); srv.listen(16)
    def pipe(a, b):
        try:
            while (d := a.recv(65536)): b.sendall(d)
        except OSError: pass
        for s in (a, b):
            try: s.shutdown(socket.SHUT_RDWR)
            except OSError: pass
    def loop():
        while True:
            c, _ = srv.accept(); t = socket.create_connection(target)
            threading.Thread(target=pipe, args=(c, t), daemon=True).start(); threading.Thread(target=pipe, args=(t, c), daemon=True).start()
    threading.Thread(target=loop, daemon=True).start()
    return srv.getsockname()[1]


# ------------------------------------------------------------ theme
def set_theme(page, dark):
    """Light/dark for Drive-family apps. They IGNORE the browser colour scheme: dark = localStorage
    starbase_drive_dark=1 BEFORE the page loads (found in PR #376). Call before the first goto; applies to
    every later page of the same context. Session(theme=...) calls this for you."""
    ctx = page.context if hasattr(page, "context") and not hasattr(page, "add_init_script") else page
    ctx.add_init_script("try{localStorage.setItem('starbase_drive_dark','%s')}catch(e){}" % ("1" if dark else "0"))


# ------------------------------------------------------------ the session (runs on CT105)
class Session:
    _open = False
    def __init__(self, browser="chromium", phone=False, testn=None, base=None, outdir="shots", theme=None, channel=None):
        # channel: "chrome" = real Google Chrome instead of Playwright's Chromium (which has no H.264/AAC/HEVC); default env
        # STARBASE_CHROME=1, else Playwright's own build. Chrome is on CT105 since 2026-11-29 (playwright install chrome). Media tests only.
        channel = channel or ("chrome" if os.environ.get("STARBASE_CHROME") else None)
        # theme: "light"/"dark" = the browser's colour preference (egui follows it); default env STARBASE_THEME, else browser default.
        # Added 2026-11-27 06:24Z: light theme was never checked on Photos #176/#177 because there was no way to ask for it.
        theme = theme or os.environ.get("STARBASE_THEME") or None
        from playwright.sync_api import sync_playwright
        # Sessions cannot be nested (Playwright sync API allows one at a time): open them one after another.
        if Session._open: raise RuntimeError("a Session is already open: Sessions cannot be nested, open them one after another (close the first, or use two `with` blocks in sequence)")
        if os.environ.get("STARBASE_PROD"):  # starbase-prod-check.py: run any test against production (2026-11-29)
            base = PROD_BASE
        elif base is None:
            base = f"http://192.168.178.105:{3100 + int(testn)}" if testn else "http://192.168.178.105:3099"
        u = urllib.parse.urlparse(base)
        self.base = f"http://localhost:{forward((u.hostname, u.port or 80))}"
        self.br, self.phone, self.outdir = browser, phone, outdir
        os.makedirs(outdir, exist_ok=True)
        self.pw = sync_playwright().start(); Session._open = True
        self.b = (self.pw.firefox.launch(headless=False) if browser == "firefox" else
                  self.pw.chromium.launch(headless=False, args=["--window-size=1300,900", "--window-position=0,0"],
                                          **({"channel": channel} if channel else {})))
        self.ctx = self.b.new_context(viewport={"width": 390, "height": 844} if phone else {"width": 1280, "height": 800}, accept_downloads=True,
                                     **({"color_scheme": theme} if theme else {}))
        if theme: set_theme(self.ctx, theme == "dark")  # Drive ignores color_scheme; see set_theme
        self.pg = self.ctx.new_page(); self.hookname = "starsheets"; self.user = None

    def __enter__(self): return self
    def __exit__(self, *a): self.close()
    def close(self):
        Session._open = False
        try: self.b.close(); self.pw.stop()
        except Exception: pass

    # -- sign in
    def signed_in(self):
        """GET api/users 200 AND the login form hidden (there is no /api/me)."""
        if self.ctx.request.get(self.base + "/api/users").status != 200: return False
        try: return not self.pg.is_visible("#ss_username")
        except Exception: return True

    def sign_in(self, user="ada", password=None, totp_secret=None):
        """API login (cookie shared with the page). With totp_secret: real typed login form incl. #ss_code (retry once)."""
        if os.environ.get("STARBASE_PROD"):  # production has one test account: every sign-in becomes claude
            if self.user not in (None, "claude", user) or (PROD_USER[0] and PROD_USER[0] != user):
                raise RuntimeError(f"PROD-SKIP: a second user ({user}) needs a test server; checks before this point stand")
            PROD_USER[0] = user; user, password, totp_secret = "claude", os.environ["CPW"], None
            print(f"USER claude on {PROD_BASE}", flush=True)  # starbase-prod-check.py refuses a PASS without this line
        password = password or USERS.get(user, user + "password")
        if not totp_secret:
            r = self.ctx.request.post(self.base + "/api/login", data=json.dumps({"username": user, "password": password}),
                                      headers={"content-type": "application/json"})
            assert r.status == 200, f"login {r.status}"
        else:
            pg = self.pg; pg.goto(self.base + "/?test", wait_until="commit")
            pg.wait_for_selector("#ss_username", state="visible", timeout=90000)
            pg.click("#ss_username"); pg.keyboard.type(user, delay=30); pg.click("#ss_password"); pg.keyboard.type(password, delay=30); pg.keyboard.press("Enter")
            pg.wait_for_selector("#ss_code", state="visible", timeout=15000)
            for attempt in range(2):
                pg.click("#ss_code"); pg.keyboard.press("Control+a"); pg.keyboard.type(totp(totp_secret), delay=30); pg.keyboard.press("Enter")
                time.sleep(2)
                if self.signed_in(): break
        self.user = user
        return self

    # -- open an app
    def open(self, app="drive", tab=None, path=None):
        """goto (wait_until=commit) + wait for the hook. tab: a Drive tab name -> run('home:<tab>', {'on': True})."""
        pg = self.pg; pg.goto(self.base + (path or APP_URL[app]), wait_until="commit")
        pg.wait_for_function("window.starsheets || window.stardocs || window.starslides", timeout=180000)
        self.hookname = pg.evaluate("['starsheets','stardocs','starslides'].find(h => window[h])")
        pg.mouse.move(640, 400); subprocess.run(["xdotool", "mousemove", "650", "450"]); time.sleep(2)
        if tab: self.hook(f"home:{tab}", on=True); time.sleep(2)
        return self

    # -- hook
    def _call(self, expr): return json.loads(self.pg.evaluate(f"{self.hookname}.wait({expr})"))
    def hook(self, target, **kw):
        r = self._call(f"{self.hookname}.run({json.dumps(target)},{json.dumps(kw)})")
        assert "ok" in r, f"{target}: {r}"
        return r["ok"]

    def snapshot(self, path=None):
        """Hook state() as a dict; `path` like 'home.photos.count' reads safely (None if any step is None/missing)."""
        st = self._call(f"{self.hookname}.state()").get("ok") or {}
        return dig(st, *path.split(".")) if path else st

    def wait_for(self, fn, secs=30, every=0.5):
        end = time.time() + secs
        while time.time() < end:
            try:
                v = fn()
                if v: return v
            except Exception: pass
            time.sleep(every)
        return None

    def wait_text(self, text, secs=30):
        """DOM text visible (a login form, toast, ...) OR a hook target label present (egui)."""
        def f():
            if self.pg.get_by_text(text).first.is_visible(): return True
            return text in (self.snapshot().get("targets") or {})
        return bool(self.wait_for(f, secs))

    # -- real input (xdotool on the X display)
    def origin(self):
        pg = self.pg; pg.bring_to_front()
        if self.br == "firefox": ox, oy = pg.evaluate("[mozInnerScreenX, mozInnerScreenY]")
        elif self.phone: ox, oy = 4, 85   # window is 1300x900 at 0,0 but the viewport is 390x844: screenX/outerWidth lie
        else: ox, oy = pg.evaluate("[screenX + (outerWidth - innerWidth) / 2, screenY + outerHeight - innerHeight]")
        return ox, oy

    def _at(self, x, y):
        ox, oy = self.origin()
        subprocess.run(["xdotool", "mousemove", str(int(ox + x)), str(int(oy + y))], check=True); time.sleep(0.3)

    def click_xy(self, x, y, button=1, ctrl=False, settle=0.8):
        self._at(x, y)
        if ctrl: subprocess.run(["xdotool", "keydown", "ctrl"])
        subprocess.run(["xdotool", "click", str(button)], check=True)
        if ctrl: subprocess.run(["xdotool", "keyup", "ctrl"])
        time.sleep(settle)

    def right_click_xy(self, x, y): self.click_xy(x, y, button=3)

    def _locate(self, text, secs=30):
        tgt = self.wait_for(lambda: (self.snapshot().get("targets") or {}).get(text), secs=3)
        if tgt: time.sleep(1.0); return (self.snapshot().get("targets") or {}).get(text) or tgt  # re-read after animations
        bb = self.wait_for(lambda: self.pg.get_by_text(text).first.bounding_box(), secs=max(secs - 3, 1))
        assert bb, f"no target or text {text!r}"
        return [bb["x"] + bb["width"] / 2, bb["y"] + bb["height"] / 2]

    def _visible_box(self, clip=None):
        """(x0, y0, x1, y1) a click may land in: `clip` if given (e.g. a dialog's visible rect), else the viewport."""
        if clip: return tuple(clip)
        w, h = self.pg.evaluate("[innerWidth, innerHeight]")
        return (0, 0, w, h)

    def reach(self, text, clip=None, tries=12):
        """Locate `text`; if its spot is outside the visible area (viewport, or `clip`), wheel-scroll at the area's centre
        until it is inside, else FAIL with a clear message. A spot outside a dialog's visible rect is not clickable:
        the click lands on the backdrop and nothing happens, silently (root cause of the PR #358 verify failure, 2026-11-30)."""
        for _ in range(tries):
            x, y = self._locate(text)
            x0, y0, x1, y1 = self._visible_box(clip)
            if x0 <= x <= x1 and y0 <= y <= y1: return x, y
            cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
            self._at(cx, cy)
            subprocess.run(["xdotool", "click", "5" if y > y1 else "4"], check=True); time.sleep(0.4)
        raise AssertionError(f"click target {text!r} at ({x:.0f},{y:.0f}) is outside the visible area {self._visible_box(clip)} "
                             f"and did not scroll into view: a click there would hit whatever is on top (backdrop)")

    def click_text(self, text, button=1, clip=None, **kw):
        """Click a hook target label (egui canvas) or, failing that, visible DOM text, with real xdotool.
        The spot must be inside the visible area (viewport, or `clip`=(x0,y0,x1,y1) for a dialog): otherwise it is
        wheel-scrolled into view first, or the call fails with a clear message (never a silent click on the backdrop)."""
        x, y = self.reach(text, clip); self.click_xy(x, y, button=button, **kw)

    def double_click_text(self, text, settle=0.8):
        """Real double-click (xdotool, one 120 ms gap) on a hook target or visible DOM text: Drive rows open on double-click."""
        x, y = self._locate(text); self._at(x, y)
        subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True); time.sleep(settle)

    def upload(self, paths, target="upload", xy=None, attempts=3, timeout=6000, opener=None, expect_request=None, request_timeout=15000):
        """Real click on the upload button (hook target `target`, or xy) and answer the file chooser. Re-reads the spot
        each attempt (toolbar re-lays out after an upload). The chooser listener (page.on "filechooser") is registered
        BEFORE the click and removed after, so it is caught whichever frame/moment the chooser opens in (fixed 2026-11-29:
        expect_file_chooser missed choosers opened in the click's own frame, avatar verify #234).
        opener: text of a button that must be opened first when `target` is not visible (e.g. "New" for the "Upload file"
        row inside the New menu); checked on EVERY attempt, because after a failed try the menu has closed and retrying
        the target alone can never succeed (cards 273/276, 6 Dec: "no file chooser after N clicks").
        expect_request: URL fragment (e.g. "api/files"); after set_files a request whose URL contains it must leave within
        request_timeout ms, else the attempt counts as failed (screenshot "upload-norequest") and is retried. Opt-in:
        callers that upload elsewhere leave it None and behave as before."""
        paths = [paths] if isinstance(paths, str) else list(paths)
        for i in range(attempts):
            time.sleep(1.0)
            if opener and not xy:
                tg = lambda: (self.snapshot().get("targets") or {}).get(target)
                if not tg():
                    self.click_text(opener)
                    if not self.wait_for(tg, secs=5):
                        self.shot("upload-noopener"); print("opener did not show target, retry", i, flush=True); continue
                    time.sleep(1.0)
            x, y = xy or self._locate(target)
            self._at(x, y)
            got = []; h = lambda c: got.append(c)
            sent = []; rq = lambda r: sent.append(r.url) if (expect_request in r.url) else None
            self.pg.on("filechooser", h)
            if expect_request: self.pg.on("request", rq)
            try:
                subprocess.run(["xdotool", "click", "1"], check=True)
                t0 = time.time()
                while not got and (time.time() - t0) * 1000 < timeout: self.pg.wait_for_timeout(100)
                if got:
                    got[0].set_files(paths)
                    if expect_request:
                        t0 = time.time()
                        while not sent and (time.time() - t0) * 1000 < request_timeout: self.pg.wait_for_timeout(100)
            finally:
                self.pg.remove_listener("filechooser", h)
                if expect_request: self.pg.remove_listener("request", rq)
            if not got:
                self.shot("upload-nochooser"); print("no chooser, retry", i, flush=True); continue
            if expect_request and not sent:
                self.shot("upload-norequest"); print(f"chooser answered but no {expect_request} request left, retry", i, flush=True); continue
            return True
        raise AssertionError(f"no file chooser/upload request after {attempts} clicks")

    def key(self, k, settle=0.8):
        subprocess.run(["xdotool", "key", "--clearmodifiers", k], check=True); time.sleep(settle)

    def shot(self, name):
        """Small screenshot to outdir/name.png (JPEG-ish size control: viewport only)."""
        p = f"{self.outdir}/{name}.png"; self.pg.screenshot(path=p); return p


# ------------------------------------------------------------ self-test
def selftest(argv):
    testn = int(argv[argv.index("--testn") + 1]) if "--testn" in argv else None  # none = base server :3099
    fails = 0
    assert len(totp("JBSWY3DPEHPK3PXP", now=59)) == 6 and totp("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", now=59) == "287082", "totp vector"
    for br, phone in (("chromium", False), ("firefox", False)):  # desktop only (James 2026-11-26)
        tag = f"{br}{'-phone' if phone else ''}"
        try:
            with Session(br, phone, testn=testn, outdir=f"shots/{tag}") as s:
                s.sign_in("ada"); assert s.signed_in(), "api/users not 200 / login form visible"
                s.open("drive", tab="photos")
                c = s.snapshot("home.photos.count"); st = s.snapshot()
                ok = isinstance(st, dict) and st.get("home") is not None
                print(f"{'PASS' if ok else 'FAIL'} [{tag}] sign in -> Drive -> Photos tab, snapshot readable, count={c}", flush=True)
                s.shot("photos"); fails += not ok
                s.pg.set_content("<button style='position:fixed;left:200px;top:200px;width:200px;height:60px' onclick=\"document.getElementById('f').click()\">upload</button><input type=file id=f style='display:none' onchange=\"document.title='got:'+this.files[0].name\">")
                open("/tmp/sbui-up.txt", "w").write("x"); s.upload("/tmp/sbui-up.txt")
                s.pg.wait_for_timeout(500); ok = s.pg.title() == "got:sbui-up.txt"
                print(f"{'PASS' if ok else 'FAIL'} [{tag}] upload() answers the file chooser", flush=True); fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{tag}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails



import os
import subprocess
import sys
import time


DONT = "paste prompt: don't explain again"


def xfocus(name):
    for _ in range(5):
        ids = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", name], capture_output=True, text=True).stdout.split()
        if ids:
            break
        time.sleep(1.0)
    assert ids, f"no X window named {name!r}"
    subprocess.run(["xdotool", "windowfocus", ids[-1]], check=True)


def clip_out(s, text):
    """Outside text on the system clipboard, after a real second window took the X focus (Firefox: blur event)."""
    if not getattr(s, "other", None):
        s.other = s.pw.chromium.launch(headless=False, args=["--window-size=300,200", "--window-position=1300,0"])
        s.other.new_page().set_content("<title>paste-other-window</title><body>other</body>")
        time.sleep(1.0)
    xfocus("paste-other-window"); time.sleep(1.0)
    subprocess.run(["xclip", "-selection", "clipboard"], input=text.encode(), check=True)
    if s.br == "firefox":
        s.pg.evaluate("window.dispatchEvent(new Event('blur'))")
    time.sleep(0.5)
    s.pg.bring_to_front()
    xfocus("Nightly" if s.br == "firefox" else "Untitled presentation"); time.sleep(1.0)


def texts(s):
    return [s.snapshot("shapeDump") or ""]


def nshapes(s):
    return s.snapshot("shapeCount") or 0


def edit_paste(s):
    s.click_text("menu:Edit"); time.sleep(1.2); s.shot("edit-menu"); s.click_text("item:Paste"); time.sleep(1.0)


def drag(s, x0, y0, x1, y1):
    s._at(x0, y0); subprocess.run(["xdotool", "mousedown", "1"]); time.sleep(0.3)
    s._at((x0+x1)//2, (y0+y1)//2); s._at(x1, y1); subprocess.run(["xdotool", "mouseup", "1"]); time.sleep(1.0)


def run(br, out):
    with Session(br, base=os.environ["SBK_BASE"], outdir=out, theme="dark") as s:
        s.sign_in("ada")
        s.open("slides")
        if br == "chromium":
            s.ctx.new_cdp_session(s.pg).send("Emulation.setFocusEmulationEnabled", {"enabled": False})
        # 1. Edit menu > Paste of a shape (own copy, no prompt)
        s.click_text("menu:Edit"); time.sleep(1.0); s.click_text("item:Select all"); time.sleep(0.8)
        s.key("ctrl+c")
        assert s.snapshot("ownCopyCurrent"), "own copy not remembered"
        n0 = nshapes(s)
        edit_paste(s)
        n1 = nshapes(s)
        s.shot("1-edit-paste-shape")
        assert n1 > n0 and not s.snapshot("pastePromptShown"), f"Edit>Paste shape: {n0}->{n1}, prompt={s.snapshot('pastePromptShown')}"
        print(f"PASS [{br}] 1 Edit>Paste of a shape: {n0}->{n1} shapes, no prompt", flush=True)
        # 2. plain text onto the slide: prompt, then Ctrl+V
        clip_out(s, "outside-slide")
        assert not s.snapshot("ownCopyCurrent"), "own copy kept after blur"
        # the browser blocks the clipboard read (what a refused permission / plain http does): readText rejects
        s.pg.evaluate("void (navigator.clipboard.readText = () => Promise.reject(new Error('blocked')))")
        edit_paste(s)
        assert s.wait_for(lambda: s.snapshot("pastePromptShown")), "paste prompt did not show"
        s.shot("2-prompt")
        s.key("ctrl+v"); time.sleep(1.5)
        assert not s.snapshot("pastePromptShown"), "prompt open after Ctrl+V"
        assert any("outside-slide" in t for t in texts(s)), texts(s)
        s.shot("3-after-ctrlv")
        print(f"PASS [{br}] 2 prompt card shown, Ctrl+V closed it and pasted text onto the slide", flush=True)
        # 3. plain text into a text box
        s.hook("slides.textBox"); time.sleep(1.0)
        subprocess.run(["xclip", "-selection", "clipboard"], input=b"into-box", check=True)
        s.key("ctrl+v"); time.sleep(1.5)
        s.shot("4-into-textbox")
        assert any("into-box" in t for t in texts(s)), texts(s)
        print(f"PASS [{br}] 3 text pasted into a text box", flush=True)
        # 4. smoke: click, type, wheel on the main content
        s0 = len(texts(s))
        cx, cy = [v / 2 for v in s.pg.evaluate("[innerWidth, innerHeight]")]
        s.click_xy(cx, cy); s.key("Return")
        subprocess.run(["xdotool", "type", "--delay", "40", "smoketype"]); time.sleep(1.0)
        assert any("smoketype" in t for t in texts(s)), ("typing had no effect", texts(s))
        s._at(cx, cy)
        for _ in range(3):
            subprocess.run(["xdotool", "click", "5"]); time.sleep(0.2)
        s.shot("5-smoke")
        print(f"PASS [{br}] smoke: click + type took effect, wheel sent", flush=True)
    return True


def main():
    brs = ["chromium", "firefox"]
    bad = 0
    for br in brs:
        try:
            run(br, f"shots/{br}")
        except Exception as ex:  # noqa: BLE001
            bad += 1
            print(f"FAIL [{br}] {type(ex).__name__}: {str(ex)[:300]}", flush=True)
    return 1 if bad else 0


sys.exit(main())
