#!/usr/bin/env python3
"""A newcomer's first pictures show in All photos without a reload. Real clicks and the real file dialog, in a fresh, empty
server of its own, over plain http on this machine's own address.
Args: on, off (both)   on = with sign-in, off = without (STARBASE_AUTH=off).
on:  the first account, All photos (empty), a first upload, a second one, then one into a folder that was there already.
off: the same; without sign-in Photos is switched on by hand, in the folder, with the page's own button.
It starts its servers itself beside the kit's, with the kit's build, and removes them and their files afterwards.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/photos-first-upload-input.py [on|off]
Exit 1 on a FAIL, 3 when a case could not be set up."""
import json, os, secrets, socket, subprocess, sys, time
from urllib.parse import quote
import starbase_ui as ui

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
WHICH = [a for a in ("on", "off") if a in sys.argv[1:]] or ["on", "off"]
BR = os.environ.get("SBK_BROWSER") or "chromium"
N = int(os.environ["SBK_BASE"].rsplit(":", 1)[1]) - 3100
AT, FAILS, INVALID = f"/srv/build/testdata/sstest{N}", [], []
run = lambda *a: subprocess.run(a, check=True, capture_output=True, text=True).stdout.strip()


def own_address():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try: s.connect(("10.255.255.255", 1)); return s.getsockname()[0]
    finally: s.close()


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"{BR} {what} | {str(d)[:400]}", flush=True)
    if not ok: FAILS.append(what)


class Fresh:
    """An empty server: a container with no files, which goes with everything in it."""
    def __init__(self, sign_in):
        self.name, self.code = f"sstest{N}-fresh-{secrets.token_hex(3)}", secrets.token_hex(8)
        self.sign_in = sign_in

    def __enter__(self):
        more = [] if self.sign_in else ["-e", "STARBASE_AUTH=off"]
        run("docker", "run", "-d", "--init", "--name", self.name, "-p", "8080", "--tmpfs", "/data", "--tmpfs", "/cache", "-e", "STORE=/data", "-e", "PORT=8080",
            "-e", "SITE=/site", "-e", f"STARSHEETS_PASSWORD={self.code}", "-e", "STARBASE_PHOTOS_WORKERS=1", "-e", "STARBASE_PHOTOS_CHILD_MB=768", "-v", f"{AT}/target/debug:/app:ro",
            "-v", f"{AT}/dist:/site:ro", "-v", "/etc/ssl/certs:/etc/ssl/certs:ro", *more, "--memory", "1536m", "--memory-swap", "1536m", "debian:13.7-slim", "/app/starsheets-server")
        self.base = f"http://{own_address()}:" + run("docker", "port", self.name, "8080/tcp").splitlines()[0].rsplit(":", 1)[1]
        return self

    def __exit__(self, *e): subprocess.run(["docker", "rm", "-f", "-v", self.name], capture_output=True)


def case(how):
    signed = how == "on"
    with Fresh(signed) as srv, ui.Session(BR, base="http://localhost:1") as s:
        s.base, req = srv.base, s.ctx.request
        J = {"content-type": "application/json"}
        post = lambda path, d=None: req.post(srv.base + path, data=json.dumps(d or {}), headers=J)
        if not s.wait_for(lambda: req.get(srv.base + "/healthz").status == 200, secs=60): raise RuntimeError("the fresh server does not answer")
        if signed:
            r = post("/api/setup", {"code": srv.code, "username": "newcomer", "name": "New Comer", "password": "newcomerpassword"})
            if not r.ok: raise RuntimeError(f"first account: {r.status} {r.text()[:200]}")
        top = "newcomer/" if signed else ""
        r = req.post(srv.base + f"/api/folders?path={quote(top[:-1])}&name=Trip")
        if not r.ok: raise RuntimeError(f"folder: {r.status} {r.text()[:200]}")
        s.open("drive", path="/?app=photos&test"); s.pg.evaluate("window.__same_page = 1")
        ph = lambda k=None: (s.snapshot("home.photos") or {}) if k is None else s.snapshot("home.photos." + k)
        say = lambda: {k: ph().get(k) for k in ("pageTitle", "count", "total", "empty", "waiting", "error", "folder", "loading")}
        all_photos = lambda: (s.click_text("photos:menu:view:all"), time.sleep(1.5))
        shot = lambda n: s.shot(f"{BR}-{how}-{n}")
        pic = lambda n: s.unique_image(n, size=(320, 240))

        def upload(n):
            s.upload(pic(n), target="photos:upload:files", opener="photos:menu:upload", expect_request="api/files")

        def shows(n, what):
            t = time.time(); ok = s.wait_for(lambda: ph("count") == n, secs=40); took = time.time() - t
            check(ok, f"sign-in {how}: {what}", f"{took:.1f} s {say()}")
            check(s.pg.evaluate("window.__same_page") == 1 and ph("pageTitle") == "All photos", f"sign-in {how}: {what}: still All photos, never reloaded", say()["pageTitle"])

        all_photos(); s.wait_for(lambda: ph("loading") is False, secs=20); time.sleep(3)
        if ph("pageTitle") != "All photos" or ph("count"): raise RuntimeError(f"not an empty All photos: {say()}")
        shot("0-empty"); upload("first")
        if signed:
            shows(1, "the first picture shows")
        else:
            time.sleep(12); shot("0b-uploaded")
            print(f"NOTE {BR} sign-in off, uploaded, Photos not switched on: {say()}", flush=True)
            s.hook("home:photos:folder", path=""); s.click_text("empty:ask:main") if s.wait_text("empty:ask:main", 15) else None
            time.sleep(2); shot("0c-switched-on"); all_photos()
            shows(1, "the first picture shows once Photos is on")
        shot("1-first"); upload("second"); shows(2, "the second picture shows"); shot("2-second")
        s.hook("home:photos:folder", path=top + "Trip"); time.sleep(3)
        if ph("folder") != top + "Trip": raise RuntimeError(f"not in the folder: {say()}")
        upload("third"); there = s.wait_for(lambda: ph("count") == 1, secs=40)
        check(there, f"sign-in {how}: a picture shows in the folder it went to", say())
        all_photos(); shows(3, "a picture put in a folder that was on already shows"); shot("3-third")


for how in WHICH:
    try: case(how)
    except Exception as e:
        INVALID.append(how); print(f"NOT RUN {BR} sign-in {how}: {type(e).__name__}: {str(e)[:500]}", flush=True)
if FAILS: print("FAILED: " + "; ".join(FAILS), flush=True); sys.exit(1)
if INVALID: print(f"INVALID: could not run: {INVALID}", flush=True); sys.exit(3)
print("ALL PASS", flush=True)
