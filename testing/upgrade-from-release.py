#!/usr/bin/env python3
"""Does a published Starbase update leave everything as it was?  (and what does going back do?)

    python3 -I testing/upgrade-from-release.py OLD_IMAGE NEW_IMAGE [--back] [--control] [--kill-only N] [--keep]
    e.g. ... ghcr.io/domeshifter/starbase:0.5.0 ghcr.io/domeshifter/starbase:latest --back

Needs Python 3 (standard library only) and Docker, run as root or with sudo on the Docker machine (the guide's
`chown 1000:1000`, and removing the files the server made, need it) (on this machine, or see "Where Docker runs").
Takes about 6 minutes with --back (clean scenario 3 min, kill scenario 3 min), about 2 minutes for
--control. It follows docs/install/docker.md literally: the same `mkdir`/`chown 1000:1000`, the same
`docker run` (only the name, the port and the folder differ, so a test never meets a real install),
and the update steps `docker stop -t 30`, `docker rm`, then the same `docker run` with the new image.
Run it with the image you are about to publish as NEW_IMAGE (after `docker pull`, or a local build).

What it does, per scenario:
 1. Starts OLD on an empty folder and seeds three made-up accounts (an owner, one who changed the
    password, one with two-step sign-in) over the server's own API: folders and files with spaces,
    accents and emoji, an .xlsx .docx .pptx .csv .md .kanban each saved several times, a file in the
    Bin, shares (view and edit, a file and a folder), public links with and without a password, a
    shared drive, a Notes notebook (labels, checklist, a note in the Bin, shared), a Kanban board
    (a card in the Bin), 12 photos with an album (shared), a favourite and a Locked picture, settings.
 2. Records what each account sees (listings, content hashes, every version and its hash, who has
    access, notes, cards, albums, link answers), then stops OLD: `clean` = the guide's `docker stop -t
    30`; `kill` = `docker kill` (power cut).
 Right after the first recording it checks the recording itself: every address answered 200 (except
    the refusals that are meant, listed in the script with reasons) and nothing is empty that the
    seeding made (files, versions, Bin, drives, notes, notes' Bin, albums, 12 photos (11 listed with thumbnails, 1 Locked),
    users, settings); otherwise "unchanged" would prove nothing. A FAIL names the address.
 3. Starts NEW on the same folder and records again. Every difference is matched against EXPECTED
    (each with the reason); anything else is a FAULT. Also: the old browser sessions still work, every
    account signs in again (two-step too, and a backup code), every file opens and saves once, reads
    back as written and keeps its earlier versions, the log has no unexplained errors, how long the
    server was away. A save that does not read back as written keeps everything it saw (the bytes, the
    versions, the server log) in STARBASE_UPGRADE_KEEP (default ~/.cache/starbase-upgrade-misses) and
    reads the file again after 2 s and 30 s.
 4. --back (clean scenario): stops NEW, starts OLD again on the same folder and says what works and
    what is refused or lost. These are reported, they are not faults: the guide has to tell them.
 --control: the comparison has to be seen failing: after the first recording one file is changed and
    one share taken away; the run passes only if the comparison names both.
 --kill-only N: only the kill scenario, up to N times one after the other, stopping at the first FAIL
    (to find a fault that shows only now and then).

What it does not prove: that the images are the published ones (a local build, or a tag that is not
the registry's newest, is taken as given); the `docker pull` step itself; settings the server does not
store (language and locale live in the browser); Photos' people and face groups; the backups feature;
anything in a browser; other CPU architectures; going back across a change of the on-disk format
(only changes that exist between OLD and NEW are exercised); Kanban boards keep no version entries, so
none are checked for them.

Where Docker runs: STARBASE_UPGRADE_RUNNER = a command that runs the shell script it is given on
stdin on the Docker machine (default `bash -s`; to use another machine put ssh in front, e.g.
`ssh DOCKER_HOST bash -s`); STARBASE_UPGRADE_HOST = the address to reach that machine's ports
(default 127.0.0.1, and then the test servers listen on 127.0.0.1 only; with another value they listen on all
network addresses while the test runs); STARBASE_UPGRADE_ROOT = parent folder for the test folders (default
/var/tmp/sb-upgrade). Containers and folders are named sb-upgrade-* and are removed at the end
(--keep leaves them). Passwords are made up per run, kept in memory, never printed and never put in
a command line. Exit 1 on any FAIL."""

import argparse
import base64
import hashlib
import hmac
import http.cookiejar
import io
import json
import os
import re
import secrets
import shlex
import signal
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fixtures  # noqa: E402

RUNNER = shlex.split(os.environ.get("STARBASE_UPGRADE_RUNNER", "bash -s"))
HOST = os.environ.get("STARBASE_UPGRADE_HOST", "127.0.0.1")
ROOT = os.environ.get("STARBASE_UPGRADE_ROOT", "/var/tmp/sb-upgrade")
if not ROOT.startswith("/") or ".." in ROOT.split("/"):
    sys.exit(f"STARBASE_UPGRADE_ROOT must be an absolute path without '..', not {ROOT!r}")
BIND = "127.0.0.1" if HOST == "127.0.0.1" else "0.0.0.0"  # a test server is open to the network only if HOST says so
shq = shlex.quote
FAILS = []
CHECKS = [0]  # how many checks ran: a run with none must never say PASS
NOTES = []  # what the guide must say / what was seen, for the closing summary


def check(ok, what):
    CHECKS[0] += 1
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def info(what):
    print("INFO " + what, flush=True)


# ---------------------------------------------------------------- what is EXPECTED to differ
# (regex on the path of a recorded value, reason). Anything not matched is a FAULT.
EXPECTED_UPDATE = [
    (r"^drives/incomplete$", "new field in the drives list: says the list is complete", lambda x, y: x == "<absent>" and y is False),
    (r"^listing\.folder_info/.*/modified$", "new: folders now carry a modified time in the listing (0.5.0 gave none)"),
    (r"^albums\[1\]/albums\[\d+\]/at$", "new: your own album's card gives the address that shows all of it, ME/ID (photos/albums.rs)",
     lambda x, y: x == "<absent>" and bool(re.fullmatch(r"uptest-\w+/[0-9a-f]+", str(y)))),
    (r"^users\[\d+\]/id$", "new, owner only: the account's fixed id, so that a removal is for this account and no later one of the same name (accounts/people.rs)",
     lambda x, y: x == "<absent>" and bool(re.fullmatch(r"[0-9a-f]{16}|c\d+", str(y)))),
]
# After going back to the old image, a recording is compared with the one the new image left.
EXPECTED_BACK = [
    (r"^drives/incomplete$", "0.5.0 does not know the field: gone again, as before the update", lambda x, y: x is False and y == "<absent>"),
    (r"^listing\.folder_info/.*/modified$", "0.5.0 gives no folder modified time: gone again, as before the update"),
    (r"^albums\[1\]/albums\[\d+\]/at$", "0.5.0 does not give the album's address: gone again, as before the update", lambda x, y: y == "<absent>"),
    (r"^users\[\d+\]/id$", "0.5.0 does not give the account's id: gone again, as before the update", lambda x, y: y == "<absent>"),
]

LOG_KNOWN = [
    (r"Photos: decisions not moved: the store's settings folder isn't readable", "first start on an empty folder, retried at next start"),
]
LOG_BAD = re.compile(r"error|panic|fail|warn|cannot|can't|couldn't|denied|corrupt|unreadable|refus|newer|unknown|invalid", re.I)


# ---------------------------------------------------------------- docker, the guide's way
def sh(script, check_rc=True):
    p = subprocess.run(RUNNER, input=script, capture_output=True, text=True)
    if check_rc and p.returncode:
        hint = ("\nThis script needs root (or sudo) on the Docker machine: it chowns the data folder to 1000:1000 "
                "like the guide and removes files the server made." if re.search(r"chown|rm -rf", script) else "")
        sys.exit(f"command failed ({p.returncode}): {script.strip()[:200]}\n{p.stderr[-500:]}{hint}")
    return p.stdout + (p.stderr if not check_rc else "")


def free_port():
    used = {int(x.rsplit(":", 1)[1]) for x in sh("ss -ltnH | awk '{print $4}'").split()}
    p = 38100
    while p in used:
        p += 1
    return p


class Box:
    """One test install: a folder pair and a container, run exactly as docs/install/docker.md says."""

    def __init__(self, scenario):
        self.made = False  # the clean-up removes a folder only if this run made it
        self.name = f"sb-upgrade-{scenario}-{secrets.token_hex(8)}"
        self.dir = f"{ROOT.rstrip('/')}/{self.name}"
        self.scanned = 0
        try:
            r = shq(ROOT)
            out = sh(f"mkdir -p {r}; if [ -L {r} ]; then echo LINK; fi; stat -c '%a' {r}", False).split()
            if not out or out[0] == "LINK" or not re.fullmatch(r"[0-7]+", out[-1]):
                sys.exit(f"refusing STARBASE_UPGRADE_ROOT {ROOT}: it is a symbolic link or cannot be inspected")
            mode = int(out[-1], 8)
            if mode & 0o002 and not mode & 0o1000:
                sys.exit(f"refusing STARBASE_UPGRADE_ROOT {ROOT}: others can write there without the sticky bit (mode {out[-1]}); use a folder only you can write")
            self.port = free_port()
            self.base = f"http://{HOST}:{self.port}/"
            d = shq(self.dir)
            sh(f"mkdir {d}")  # no -p: fails if the name exists (also as a link)
            self.made = True
            sh(f"mkdir {d}/data {d}/backups && chown 1000:1000 {d}/data {d}/backups")
        except BaseException:
            self.drop()
            raise

    def run(self, image):  # the guide's docker run (name, port and folders are the test's own)
        self.scanned = 0  # a new container has a new log
        sh(f"docker run -d --name {self.name} --restart unless-stopped -p {BIND}:{self.port}:8080 "
           f"--memory 1536m --memory-swap 1536m -v {shq(self.dir + '/data')}:/data -v {shq(self.dir + '/backups')}:/backups {shq(image)}")
        return self.wait_up()

    def wait_up(self, limit=120):
        t0 = time.time()
        while time.time() - t0 < limit:
            try:
                urllib.request.urlopen(self.base + "api/login", timeout=3)
            except urllib.error.HTTPError:
                return time.time()  # any HTTP answer: the server is there
            except Exception:
                pass
            if "running" not in sh(f"docker inspect -f '{{{{.State.Status}}}}' {self.name}", False):
                return None
            time.sleep(0.5)
        return None

    def log(self):
        return sh(f"docker logs {self.name} 2>&1", False)

    def stop_clean(self):  # the guide's update steps
        sh(f"docker stop -t 30 {self.name} && docker rm {self.name}")

    def stop_kill(self):
        sh(f"docker kill {self.name} && docker rm {self.name}")

    def drop(self):
        sh(f"docker rm -f {self.name} >/dev/null 2>&1", False)
        if not self.made:
            return
        if not os.path.basename(self.dir).startswith("sb-upgrade-"):
            print(f"not removing {self.dir}: not one of this test's folders")
            return
        sh(f"rm -rf {shq(self.dir)}", False)
        if "exists" in sh(f"test -e {shq(self.dir)} && echo exists", False):
            print(f"CLEAN-UP LEFT BEHIND on the Docker machine: folder {self.dir} (needs root to remove)")


# ---------------------------------------------------------------- HTTP
def q(s):
    return urllib.parse.quote(s, safe="")


SEEN = None  # while record() runs: every (method, address, status) it asked, for audit()


class Api:
    def __init__(self, base):
        self.base = base
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def call(self, m, path, body=None, ct=None, h=None):
        """-> (status, parsed JSON or bytes, lower-case headers)."""
        data = body if isinstance(body, bytes) else (json.dumps(body).encode() if body is not None else None)
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if data is not None:
            rq.add_header("Content-Type", ct or "application/json")
        for k, v in (h or {}).items():
            rq.add_header(k, v)
        try:
            with self.op.open(rq, timeout=120) as r:
                code, b, hd = r.status, r.read(), {k.lower(): v for k, v in r.headers.items()}
        except urllib.error.HTTPError as e:
            code, b, hd = e.code, e.read(), {k.lower(): v for k, v in e.headers.items()}
        if SEEN is not None:
            SEEN.append((m, re.sub(r"(?<=/)(?=[^/]*\d)[^/]{6,}", "{id}", path.split("?")[0]), code))
        try:
            v = b if m == "GET" and re.fullmatch(r"api/files/[^/]+(/raw|/versions/[^/]+)?", path.split("?")[0]) else json.loads(b)
        except Exception:
            v = b
        return code, v, hd

    def ok(self, m, path, body=None, ct=None, h=None, want=(200, 201)):
        r = self.call(m, path, body, ct, h)
        if r[0] not in want:
            sys.exit(f"{m} {path.split('?')[0]} -> {r[0]} {str(r[1])[:200]}")
        return r[1]


LAST_STEP = {}


def totp(secret, user):
    """Six digits for now; each 30 s step can be used once, so wait for the next one if it was used."""
    key = base64.b32decode(secret.upper() + "=" * (-len(secret) % 8))
    step = int(time.time() // 30)
    if LAST_STEP.get(user, -1) >= step:
        time.sleep(30 - time.time() % 30 + 1)
        step = int(time.time() // 30)
    LAST_STEP[user] = step
    d = hmac.new(key, struct.pack(">Q", step), hashlib.sha1).digest()
    o = d[-1] & 15
    return f"{(struct.unpack('>I', d[o:o + 4])[0] & 0x7fffffff) % 10**6:06d}"


class Person:
    def __init__(self, base, username, name, password):
        self.base, self.username, self.name, self.password = base, username, name, password
        self.secret = None
        self.backup = []
        self.api = Api(base)

    def login(self, code=None):
        a = Api(self.base)
        body = {"username": self.username, "password": self.password}
        if self.secret and code is None:
            code = totp(self.secret, self.username)
        if code:
            body["code"] = code
        r = a.call("POST", "api/login", body)
        if r[0] != 200:
            sys.exit(f"sign-in of {self.username}: {r[0]}")
        return a


# ---------------------------------------------------------------- fixtures
def zip_rev(base_bytes, n):
    """An .xlsx/.docx/.pptx 'edited' n times: the same package plus one more part."""
    out = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(base_bytes)) as z, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as o:
        for i in z.infolist():
            o.writestr(i.filename, z.read(i.filename))
        o.writestr(zipfile.ZipInfo(f"customXml/revision-{n}.txt", (2026, 1, 1, 0, 0, 0)), f"revision {n}\n" * (n + 3))
    return out.getvalue()


def pptx_base():
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as o:
        o.writestr("[Content_Types].xml", '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                   '<Default Extension="xml" ContentType="application/xml"/></Types>')
        o.writestr("ppt/presentation.xml", "<p:presentation xmlns:p='urn:x'/>")
    return out.getvalue()


MIME = {"csv": "text/csv", "md": "text/markdown", "kanban": "application/json"}


def mime(name):
    return MIME.get(name.rsplit(".", 1)[-1], "application/octet-stream")


def upload(api, folder, name, data):
    r = api.ok("POST", f"api/files?folder={q(folder)}&name={q(name)}&as_is=1", data, mime(name))
    return r["id"]


def save(api, fid, data, name="x.bin", ver="*"):
    return api.call("PUT", f"api/files/{fid}", data, mime(name), {"If-Match": ver})


# ---------------------------------------------------------------- seeding
def seed(box, pw, ph_dir):
    """Returns (people, facts). people = [owner, second, third]."""
    code = re.search(r"setup code: ([0-9a-f]+)", box.log()).group(1)
    own = Person(box.base, "uptest-owner", "Owner Test", pw["owner"])
    sec = Person(box.base, "uptest-second", "Second Test", pw["second"])
    thr = Person(box.base, "uptest-third", "Third Test", pw["third"])
    a = own.api
    a.ok("POST", "api/setup", {"code": code, "username": own.username, "name": own.name, "password": own.password})
    for p in (sec, thr):
        a.ok("POST", "api/users", {"username": p.username, "name": p.name, "password": p.password})
        p.api.ok("POST", "api/login", {"username": p.username, "password": p.password})
    facts = {"links": [], "files": {}}
    O, S, T = own.username, sec.username, thr.username
    t = fixtures
    d = ph_dir

    # --- Drive: folders and files with spaces, accents, emoji; each saved several times
    for parent, name in [(O, "Reports é"), (O, "Plans \U0001F4C1"), (f"{O}/Plans \U0001F4C1", "Sub folder"), (O, "Fotos \U0001F4F7"), (S, "Second ü"), (T, "Third")]:
        a_ = {O: a, S: sec.api, T: thr.api}[parent.split("/")[0]]
        a_.ok("POST", f"api/folders?path={q(parent)}&name={q(name)}", {})
    xlsx = open(f"{d}/stock.xlsx", "rb").read()
    docx = open(f"{d}/two-page.docx", "rb").read()
    pptx = pptx_base()
    plan = [  # (folder, name, versions as byte strings)
        (f"{O}/Reports é", "Q1 budget é.xlsx", [zip_rev(xlsx, i) for i in range(4)]),
        (f"{O}/Reports é", "Minutes ü.docx", [zip_rev(docx, i) for i in range(3)]),
        (f"{O}/Plans \U0001F4C1/Sub folder", "Pitch deck.pptx", [zip_rev(pptx, i) for i in range(3)]),
        (O, "data é.csv", [("a,b\n" + "".join(f"{i},{j}\n" for j in range(5 + i))).encode() for i in range(4)]),
        (O, "notes \U0001F4DD.md", [(f"# Notes\n" + "line é\n" * (i + 1)).encode() for i in range(4)]),
        (f"{S}/Second ü", "second notes.md", [f"second v{i}\n".encode() for i in range(3)]),
        (f"{T}/Third", "third data.csv", [f"x,y\n{i},{i}\n".encode() for i in range(3)]),
    ]
    owners = {O: a, S: sec.api, T: thr.api}
    for folder, name, vs in plan:
        api = owners[folder.split("/")[0]]
        fid = upload(api, folder, name, vs[0])
        for v in vs[1:]:
            time.sleep(1.1)
            r = save(api, fid, v, name)
            if r[0] != 200:
                sys.exit(f"seed save {name}: {r[0]} {r[1]}")
        facts["files"][name] = fid
    # a file in the Bin
    fid = upload(a, O, "old draft é.md", b"to the bin\n")
    a.ok("DELETE", f"api/files/{fid}", want=(200, 204))
    # named version
    vs = a.ok("GET", f"api/files/{facts['files']['notes \U0001F4DD.md']}/versions")
    if vs:
        a.call("POST", f"api/files/{facts['files']['notes \U0001F4DD.md']}/versions/{q(vs[0]['v'])}/name?name={q('First draft é')}")

    # --- sharing: a file (edit), a file (view), a folder, and from the others to the owner
    if not os.environ.get("STARBASE_UPGRADE_SEE_NOSHARE"):  # a control: leaves one share out, to see the audit name it
        a.ok("POST", f"api/files/{facts['files']['Q1 budget é.xlsx']}/sharing", {"people": {S: "edit"}})
    a.ok("POST", f"api/files/{facts['files']['Minutes ü.docx']}/sharing", {"people": {T: "view", S: "view"}})
    a.ok("POST", f"api/folders/sharing?path={q(O + '/Plans ' + chr(0x1F4C1))}", {"people": {T: "edit"}})
    sec.api.ok("POST", f"api/files/{facts['files']['second notes.md']}/sharing", {"people": {O: "view"}})
    thr.api.ok("POST", f"api/files/{facts['files']['third data.csv']}/sharing", {"people": {O: "edit"}})
    # --- public links: without and with a password
    r = a.ok("POST", f"api/files/{facts['files']['Pitch deck.pptx']}/sharing", {"public": {"on": True}})
    facts["links"].append((r["public"]["token"], None))
    r = a.ok("POST", f"api/files/{facts['files']['data é.csv']}/sharing", {"public": {"on": True, "password": pw["link"]}})
    facts["links"].append((r["public"]["token"], pw["link"]))

    # --- a shared drive with members and files
    dr = a.ok("POST", "api/drives", {"name": "Team é"})
    a.ok("PUT", f"api/drives/{dr['id']}/members", {"members": [[O, "manager"], [S, "editor"], [T, "viewer"]], "version": dr["version"]})
    upload(a, "+" + dr["id"], "team plan é.md", b"# team\n")
    sec.api.ok("POST", f"api/folders?path={q('+' + dr['id'])}&name={q('Drive sub')}", {})
    upload(sec.api, "+" + dr["id"] + "/Drive sub", "from second.csv", b"p,q\n1,2\n")

    # --- Notes: notebook, notes, labels, checklist, a note in the Bin, shared
    nb = a.ok("POST", "api/notes", {"name": "Notizen é"})["id"]
    g = a.call("GET", f"api/notes/{nb}")
    body = {"format": 1, "notes": [
        {"id": "n1", "title": "One é", "text": "hello \U0001F600", "labels": ["red", "work"], "checklist": [{"text": "milk", "done": True}, {"text": "eggs", "done": False}]},
        {"id": "n2", "title": "Two", "text": "second note", "labels": ["work"]},
        {"id": "n3", "title": "Three", "text": "goes to the Bin"}]}
    a.ok("PUT", f"api/notes/{nb}", body, h={"If-Match": g[2]["etag"].strip('"')})
    a.ok("POST", f"api/notes/{nb}/items/n3/bin", {})
    a.ok("PUT", f"api/notes/{nb}/share", {"people": {S: "edit"}})
    sn = sec.api.ok("POST", "api/notes", {"name": "Second's book"})["id"]
    g = sec.api.call("GET", f"api/notes/{sn}")
    sec.api.ok("PUT", f"api/notes/{sn}", {"format": 1, "notes": [{"id": "s1", "title": "S", "text": "mine"}]}, h={"If-Match": g[2]["etag"].strip('"')})

    # --- Kanban: board, cards, one card in the Bin, shared
    card = lambda n, t: {"uid": n, "title": t, "description": f"about {t}", "label": "blue" if n % 2 else "", "due": "2027-01-0%d" % n, "checklist": [[n == 1, "step"]]}
    board = {"columns": [{"name": "To do é", "limit": None, "cards": [card(1, "one"), card(2, "two")]}, {"name": "Done", "limit": None, "cards": [card(3, "three")]}],
             "numbering": True, "last_number": 4}
    bid = upload(a, O, "Board é.kanban", json.dumps(board).encode())
    a.ok("POST", f"api/files/{bid}/kanban/2/bin", {})
    a.ok("POST", f"api/files/{bid}/sharing", {"people": {S: "edit"}})
    facts["files"]["Board é.kanban"] = bid

    # --- Photos: 12 pictures, an album (shared), a favourite, one Locked
    pf = f"{O}/Fotos \U0001F4F7"
    ids = []
    for i in range(1, 13):
        ids.append(upload(a, pf, f"dates-{i:02d}.jpg", open(f"{d}/dates-{i:02d}.jpg", "rb").read()))
    a.ok("POST", f"api/photos/enable?folder={q(pf)}", {})
    for _ in range(120):
        rows = a.ok("GET", f"api/photos?folder={q(pf)}&sub=1")["photos"]
        if len(rows) == 12 and all(r["state"] != "pending" for r in rows):
            break
        time.sleep(1)
    al = a.ok("POST", "api/photos/albums", {"name": "Trip é", "files": ids[:4]})["id"]
    a.ok("POST", f"api/photos/albums/{O}/{al}/members", {"members": [[S, "viewer"]]})
    a.ok("POST", f"api/files/{ids[1]}/star", {})
    a.ok("POST", "api/photos/locked/add", {"files": [ids[11]]})
    facts["photo_folder"] = pf

    # --- settings, a changed password, two-step sign-in
    a.ok("POST", "api/me/appearance", {"scheme": "dark"})
    a.ok("POST", "api/me/settings", {"changes": {"compact": {"v": True}, "drive.view": {"v": "grid"}}})
    sec.api.ok("POST", "api/me/appearance", {"scheme": "light"})
    old_pw = sec.password
    sec.password = pw["second2"]
    sec.api.ok("POST", "api/me", {"current_password": old_pw, "password": sec.password})
    st = thr.api.ok("POST", "api/me/2fa/start", {})
    thr.secret = st["secret"]
    thr.backup = thr.api.ok("POST", "api/me/2fa/on", {"code": totp(thr.secret, T)})["backup_codes"]
    return [own, sec, thr], facts


# ---------------------------------------------------------------- recording
def sha(b):
    return hashlib.sha256(b if isinstance(b, bytes) else json.dumps(b, sort_keys=True).encode()).hexdigest()[:16]


def drop(d, *keys):
    return {k: v for k, v in d.items() if k not in keys} if isinstance(d, dict) else d


def record(person, facts, links=None):
    """Everything this person sees, as plain data."""
    global SEEN
    SEEN = []
    api = person.login()
    S = {}
    c, fl, _ = api.call("GET", "api/files")
    S["listing.status"] = c
    for k in ("folders", "folder_info", "shared", "extra_folders"):
        S["listing." + k] = fl.get(k)
    S["listing.people"] = sorted(p.get("username", str(p)) if isinstance(p, dict) else str(p) for p in fl.get("people") or [])
    for f in fl.get("files") or []:
        key = f"file[{f.get('folder')}/{f.get('name')}]"
        S[key + ".row"] = drop(f, "opened")  # opening a file for this very recording stamps it
        c, raw, _ = api.call("GET", f"api/files/{f['id']}")
        S[key + ".content"] = (c, sha(raw) if isinstance(raw, bytes) else sha(raw))
        c, vs, _ = api.call("GET", f"api/files/{f['id']}/versions")
        S[key + ".versions.status"] = c
        for v in vs if isinstance(vs, list) else []:
            c2, b2, _ = api.call("GET", f"api/files/{f['id']}/versions/{q(v['v'])}")
            S[f"{key}.versions[{v['v']}]"] = {"row": v, "content": sha(b2)}
        c, sh_, _ = api.call("GET", f"api/files/{f['id']}/sharing")
        S[key + ".sharing"] = (c, sh_)
    S["bin"] = api.call("GET", "api/bin")[:2]
    c, dl, _ = api.call("GET", "api/drives")
    S["drives"] = dl
    for d in (dl.get("drives") if isinstance(dl, dict) else []) or []:
        S[f"drive[{d['name']}]"] = api.call("GET", f"api/drives/{d['id']}")[:2]
    c, nl, _ = api.call("GET", "api/notess" if os.environ.get("STARBASE_UPGRADE_SEE_BAD") else "api/notes")
    S["notes.list"] = nl
    for r in (nl.get("rows") if isinstance(nl, dict) else []) or []:
        c, body, _ = api.call("GET", f"api/notes/{r['id']}")
        S[f"notebook[{r['name']}].content"] = (c, body)
        S[f"notebook[{r['name']}].share"] = api.call("GET", f"api/notes/{r['id']}/share")[:2]
    S["notes.bin"] = api.call("GET", "api/notes/bin")[:2]
    S["albums"] = api.call("GET", "api/photos/albums")[:2]
    if person.username == "uptest-owner":
        pf = facts["photo_folder"]
        c, ph, _ = api.call("GET", f"api/photos?folder={q(pf)}&sub=1")
        S["photos.status"] = c
        for p in (ph.get("photos") if isinstance(ph, dict) else []) or []:
            S[f"photo[{p['name']}]"] = p
            S[f"photo[{p['name']}].thumb"] = sha(api.call("GET", f"api/photos/thumb/{p['id']}/256")[1])
        S["photos.enabled"] = ph.get("enabled") if isinstance(ph, dict) else None
        api.call("POST", "api/photos/locked/unlock", {"password": person.password})
        S["locked"] = api.call("GET", "api/photos/locked")[:2]
        api.call("POST", "api/photos/locked/lock", {})
        S["locked.after_lock"] = api.call("GET", "api/photos/locked")[:2]
        for i, (tok, pw) in enumerate(links or []):
            pub = Api(person.base)
            S[f"link[{i}].meta"] = pub.call("GET", f"api/public/{tok}/meta")[:2]
            S[f"link[{i}].no_password"] = pub.call("GET", f"api/public/{tok}/content", h={"x-starbase-viewer": "1"})[0]
            if pw:
                S[f"link[{i}].unlock_wrong"] = pub.call("POST", f"api/public/{tok}", b"pw=wrong-guess", "application/x-www-form-urlencoded")[0]
                S[f"link[{i}].unlock"] = pub.call("POST", f"api/public/{tok}", f"pw={q(pw)}".encode(), "application/x-www-form-urlencoded")[0]
            c, body, _ = pub.call("GET", f"api/public/{tok}/content", h={"x-starbase-viewer": "1"})
            S[f"link[{i}].content"] = (c, sha(body))
            c, body, _ = pub.call("GET", f"api/public/{tok}/download")
            S[f"link[{i}].download"] = (c, sha(body))
        c, us, _ = api.call("GET", "api/users")
        S["users"] = us
    c, st, _ = api.call("GET", "api/me/settings")
    S["settings"] = drop(st, "now")
    RECORDED[person.username] = SEEN
    SEEN = None
    return S


RECORDED = {}  # username -> (method, address, status) of the latest record()
# Answers that are meant to be refused (address pattern, status, why). Anything else not 200 is a FAIL.
REFUSED_BY_DESIGN = [  # (method address, status, how often, why)
    ("POST api/public/{id}", 401, 1, "wrong password for the password-protected link"),
    ("GET api/public/{id}/meta", 401, 1, "the password-protected link asked before unlocking"),
    ("GET api/public/{id}/content", 401, 1, "the password-protected link's viewer asked before unlocking"),
    ("GET api/public/{id}/content", 404, 1, "the viewer address of the .csv link: only office files have a viewer"),
]


def audit(people, S, facts):
    """After the FIRST recording: the recording itself must be sound, or 'unchanged' proves nothing.
    Every address answered 200 (except the refusals above) and nothing important is empty."""
    refused, bad = {}, []
    for u, seen in RECORDED.items():
        for m, path, code in seen:
            if code in (200, 201):
                continue
            if any(f"{m} {path}" == a and code == c for a, c, _, _ in REFUSED_BY_DESIGN):
                refused[(f"{m} {path}", code)] = refused.get((f"{m} {path}", code), 0) + 1
            else:
                bad.append(f"{u}: {m} {path} -> {code}")
    for a, c, n, why in REFUSED_BY_DESIGN:
        got = refused.get((a, c), 0)
        info(f"refused as meant: {a} -> {c} {got}x ({why})")
        if got != n:
            bad.append(f"{a} -> {c} expected {n}x, seen {got}x")
    check(not bad, "every recorded address answered 200 or a refusal that is meant" + ("" if not bad else ": " + "; ".join(sorted(set(bad))[:8])))
    own = S["uptest-owner"]
    keys = list(own)
    files = [k for k in keys if re.fullmatch(r"file\[.*\]\.row", k)]
    need = {
        "owner files": len(files) >= 8,
        "owner: a file with 2 or more versions": any(len([k for k in keys if k.startswith(f[:-4] + ".versions[")]) >= 2 for f in files),
        "owner bin": bool(flat(own["bin"][1])),
        "drives": bool((own["drives"] or {}).get("drives")),
        "notes": bool((own["notes.list"] or {}).get("rows")),
        "albums": bool(flat(own["albums"][1])),
        "11 photos with a thumbnail": len([k for k in keys if re.fullmatch(r"photo\[.*\]\.thumb", k)]) == 11,
        "the 1 Locked picture (12 in all)": any("[0]" in k for k in flat(own["locked"][1])),
        "users": bool(own.get("users")),
        "settings": bool(own["settings"]),
    }
    for who, st in S.items():
        need[f"{who}: something to see"] = bool(st["listing.files"] if "listing.files" in st else [k for k in st if k.startswith("file[")]) or bool(st.get("listing.shared") or st.get("drives"))
        need[f"{who}: settings"] = bool(st["settings"])
    for what, ok in need.items():
        check(ok, f"first recording is not empty: {what}")
    audit_facts(people, S, facts)


def holds(body, user, role):
    """True if somewhere in body the person is given that role (as {user: role} or as a row with both)."""
    if isinstance(body, dict):
        if body.get(user) == role or (user in body.values() and role in body.values()):
            return True
        return any(holds(v, user, role) for v in body.values())
    if isinstance(body, list):
        if len(body) == 2 and body[0] == user and body[1] == role:
            return True
        return any(holds(v, user, role) for v in body)
    return False


def audit_facts(people, S, facts):
    """The first recording must hold what the seed did, seen from both sides, or 'unchanged' proves nothing."""
    O, Sc, T = (p.username for p in people)
    own, sec, thr = S[O], S[Sc], S[T]
    ROLE = {"edit": ("edit", "editor"), "view": ("view", "viewer")}

    def row(st, name):
        return next((st[k] for k in st if re.fullmatch(r"file\[.*/" + re.escape(name) + r"\]\.row", k)), None)

    def sharing(st, name):
        k = next((k for k in st if re.fullmatch(r"file\[.*/" + re.escape(name) + r"\]\.sharing", k)), None)
        return st[k] if k else (None, None)
    # file shares: (file, owner, person, role)
    for name, who, person, role in [("Q1 budget é.xlsx", O, Sc, "edit"), ("Minutes ü.docx", O, T, "view"), ("Minutes ü.docx", O, Sc, "view"),
                                    ("second notes.md", Sc, O, "view"), ("third data.csv", T, O, "edit"), ("Board é.kanban", O, Sc, "edit")]:
        c, body = sharing(S[who], name)
        check(c == 200 and holds(body, person, role), f"seed held: {name} is shared by {who} with {person} ({role}), owner's side" + ("" if c == 200 and holds(body, person, role) else f" (status {c}, saw {str(body)[:200]})"))
        r = row(S[person], name)
        check(bool(r) and r.get("role") in ROLE[role], f"seed held: {person} sees {name} as {role}, receiver's side" + ("" if r else " (not in the list)") + (f" (saw role {r.get('role')})" if r and r.get("role") not in ROLE[role] else ""))
    plans = json.dumps([thr.get("listing.shared"), thr.get("listing.extra_folders"), thr.get("listing.folders")], ensure_ascii=False)
    check("Plans \U0001F4C1" in plans, "seed held: the folder 'Plans' shared with " + T + " is in their list (the owner's side of a folder share is not recorded)")
    # public links
    want = {"link[0].meta": 200, "link[0].no_password": 200, "link[0].content": 200, "link[0].download": 200,
            "link[1].meta": 401, "link[1].no_password": 401, "link[1].unlock_wrong": 401, "link[1].unlock": 200, "link[1].content": 404, "link[1].download": 200}
    got = {k: (own.get(k)[0] if isinstance(own.get(k), (tuple, list)) else own.get(k)) for k in want}
    check(got == want, "seed held: both public links answer as set (no password: opens; password: refuses, wrong password refused, right one opens)" + ("" if got == want else f": {got}"))
    # the note share and the notes
    nb = "Notizen é"
    c, body = own.get(f"notebook[{nb}].share", (None, None))
    check(c == 200 and holds(body, Sc, "edit"), f"seed held: notebook {nb} is shared with {Sc} (edit), owner's side" + ("" if c == 200 and holds(body, Sc, "edit") else f" (status {c}, saw {str(body)[:200]})"))
    c, body = sec.get(f"notebook[{nb}].content", (None, None))
    check(c == 200 and "One é" in json.dumps(body, ensure_ascii=False), f"seed held: {Sc} can open the shared notebook {nb}")
    c, body = own.get(f"notebook[{nb}].content", (None, None))
    st = {n.get("id"): n.get("state") for n in (body.get("notes") or [])} if isinstance(body, dict) else {}
    check(c == 200 and st.get("n3") == "binned" and st.get("n1") != "binned" and st.get("n2") != "binned", "seed held: of the notes n1, n2, n3, only n3 is in the Bin" + f" (saw {st})" * (st.get("n3") != "binned"))
    # the album and its members
    ab = own["albums"][1]
    trip = next((a_ for a_ in (ab.get("albums") or []) if a_.get("name") == "Trip é"), None) if isinstance(ab, dict) else None
    ok = bool(trip) and trip.get("count") == 4 and len(trip.get("files") or []) == 4 and trip.get("people") == 1 and trip.get("shared") is True
    check(ok, "seed held: album 'Trip é' has its 4 pictures and 1 member, owner's side" + ("" if ok else f" (saw {str(ab)[:300]})"))
    sb = sec["albums"][1]
    check(isinstance(sb, dict) and any(a_.get("name") == "Trip é" for a_ in (sb.get("shared") or [])), f"seed held: {Sc} sees the album 'Trip é' in the albums shared with them (the viewer role itself is not in the answer)")
    # the board: its cards, and the one in its Bin
    bid = facts["files"]["Board é.kanban"]
    c, raw, _ = people[0].api.call("GET", f"api/files/{bid}")
    try:
        board = raw if isinstance(raw, dict) else json.loads(raw)
    except Exception:
        board = None
    cols = [(c_.get("name"), [x.get("title") for x in c_.get("cards", [])]) for c_ in (board or {}).get("columns", [])]
    text = json.dumps(board, ensure_ascii=False)
    ok = c == 200 and cols == [("To do é", ["one"]), ("Done", ["three"])] and "two" in text
    check(ok, "seed held: the board has 'one' and 'three' in their columns and 'two' only in its Bin" + ("" if ok else f" (status {c}, saw {text[:300]})"))


def flat(v, path="", out=None):
    out = {} if out is None else out
    if isinstance(v, dict):
        for k, x in v.items():
            flat(x, f"{path}/{k}" if path else str(k), out)
        if not v:
            out[path] = "{}"
    elif isinstance(v, (list, tuple)):
        for i, x in enumerate(v):
            flat(x, f"{path}[{i}]", out)
        if not v:
            out[path] = "[]"
    else:
        out[path] = v
    return out


def diff(a, b):
    fa, fb = flat(a), flat(b)
    return [(p, fa.get(p, "<absent>"), fb.get(p, "<absent>")) for p in sorted(set(fa) | set(fb)) if fa.get(p, "<absent>") != fb.get(p, "<absent>")]


def compare(who, before, after, expected, label):
    """-> list of faults (path, old, new). Prints every difference with its reason."""
    faults = []
    ds = diff(before, after)
    n = len(flat(before))
    print(f"-- {who}: {n} recorded values compared ({label}), {len(ds)} differ", flush=True)
    for p, x, y in ds:
        why = next((e[1] for e in expected if re.search(e[0], p) and (len(e) < 3 or e[2](x, y))), None)
        print(f"   {'expected' if why else 'FAULT   '} {p}: {str(x)[:90]} -> {str(y)[:90]}" + (f"   [{why}]" if why else ""), flush=True)
        if not why:
            faults.append((p, x, y))
    return faults, n


# ---------------------------------------------------------------- the checks after an update
def edited(name, data):
    ext = name.rsplit(".", 1)[-1]
    if ext in ("xlsx", "docx", "pptx"):
        with zipfile.ZipFile(io.BytesIO(data)) as z:  # same input, same output: no clock inside
            n = 100 + sum(1 for x in z.namelist() if x.startswith("customXml/revision-"))
        return zip_rev(data, n)
    if ext == "kanban":
        b = json.loads(data)
        b["columns"][0]["cards"][0]["title"] += " (saved)"
        return json.dumps(b).encode()
    return data + b"saved once more\n"


def same(name, a, b):
    """The saved file reads back as written (a board may come back with its JSON laid out differently)."""
    if name.endswith(".kanban"):
        try:
            def plain(x):  # the server stamps an edited card with who changed it and when
                if isinstance(x, dict):
                    return {k: plain(v) for k, v in x.items() if k != "changed"}
                return [plain(v) for v in x] if isinstance(x, list) else x
            return plain(json.loads(a)) == plain(json.loads(b))
        except Exception:
            return False
    return a == b


SEE_MISS = bool(os.environ.get("STARBASE_UPGRADE_SEE_MISS"))  # a control: makes one file look changed, to see the report
MISS_DIR = os.environ.get("STARBASE_UPGRADE_KEEP", os.path.join(os.path.expanduser("~"), ".cache", "starbase-upgrade-misses"))


def zip_parts(b):
    try:
        with zipfile.ZipFile(io.BytesIO(b)) as z:
            return {i.filename: hashlib.sha256(z.read(i.filename)).hexdigest()[:10] for i in z.infolist()}
    except Exception as e:
        return {"<not a zip>": str(e)[:40]}


def miss_report(api, f, tag, who, want, raw, before, c_save, r, now_c, now, box):
    """A saved file did not read back as written: keep everything, say what it looks like, look again later."""
    d = os.path.join(MISS_DIR, f"{time.strftime('%H%M%S')}-{tag.replace(' ', '_')}-{who}-{re.sub(r'[^A-Za-z0-9.]', '_', f['name'])}")
    os.makedirs(d, exist_ok=True)

    def put(n, b):
        open(os.path.join(d, n), "wb").write(b if isinstance(b, bytes) else json.dumps(b, indent=1, default=str).encode())
    put("want", want)
    put("opened-before", raw)
    put("read-back", now)
    put("save-answer.json", {"status": r[0], "body": r[1] if not isinstance(r[1], bytes) else r[1].decode("utf-8", "replace")})
    put("versions-before.json", before)
    vl = api.call("GET", f"api/files/{f['id']}/versions")
    put("versions-after.json", vl[1] if vl[0] == 200 else {"status": vl[0]})
    for v in (vl[1] if isinstance(vl[1], list) else []):
        put("version-" + re.sub(r"[^A-Za-z0-9]", "_", str(v["v"])), api.call("GET", f"api/files/{f['id']}/versions/{q(v['v'])}")[1])
    row = [x for x in api.call("GET", "api/files")[1].get("files") or [] if x["id"] == f["id"]]
    put("listing-row.json", row[0] if row else {})
    put("server-log.txt", (box.log() if box else "").encode())
    kinds = []
    if isinstance(now, bytes):
        if now_c != 200:
            kinds.append(f"an error answer ({now_c})")
        if now == want:
            kinds.append("want")
        if now == raw:
            kinds.append("the bytes opened before")
        for v in (vl[1] if isinstance(vl[1], list) else []):
            if api.call("GET", f"api/files/{f['id']}/versions/{q(v['v'])}")[1] == now:
                kinds.append(f"older version {v['v']}")
    print(f"   read back (status {now_c}, {len(now) if isinstance(now, bytes) else '?'} bytes) equals: {', '.join(kinds) or 'none of want / opened-before / any version / an error answer'}", flush=True)
    if f["name"].rsplit(".", 1)[-1] in ("xlsx", "docx", "pptx") and isinstance(now, bytes):
        pw, pn = zip_parts(want), zip_parts(now)
        print(f"   zip parts differing (want vs read back): {sorted(k for k in set(pw) | set(pn) if pw.get(k) != pn.get(k))[:8]}", flush=True)
    for wait in (2, 28):  # 2 s and 30 s after the first look
        time.sleep(wait)
        c2, b2, _ = api.call("GET", f"api/files/{f['id']}")
        print(f"   read again after {2 if wait == 2 else 30} s: status {c2}, equals want: {isinstance(b2, bytes) and same(f['name'], b2, want)}", flush=True)
        put(f"read-after-{2 if wait == 2 else 30}s", b2)
    print(f"   everything kept in {d}", flush=True)


def save_once(people, tag, box=None):
    """Every file an account may change opens and saves once; its earlier versions stay."""
    done, bad = set(), 0
    for p in (people[1], people[2], people[0]):  # the editors first: their own role is tested
        api = p.login()
        for f in api.call("GET", "api/files")[1].get("files") or []:
            ext = f["name"].rsplit(".", 1)[-1]
            if f["id"] in done or f.get("role") not in ("owner", "edit", "editor") or ext not in ("csv", "md", "xlsx", "docx", "pptx", "kanban"):
                continue
            done.add(f["id"])
            c, raw, _ = api.call("GET", f"api/files/{f['id']}")
            before = [v["v"] for v in api.call("GET", f"api/files/{f['id']}/versions")[1]]
            if c != 200:
                bad += 1
                print(f"   {tag} {p.username} {f['name']}: open refused: {c} {str(raw)[:80]} (role {f.get('role')})", flush=True)
                continue
            time.sleep(1.1)
            want = edited(f["name"], raw)
            r = save(api, f["id"], want, f["name"], f["version"])
            after = [v["v"] for v in api.call("GET", f"api/files/{f['id']}/versions")[1]]
            now_c, now, _ = api.call("GET", f"api/files/{f['id']}")
            if SEE_MISS and f["name"].endswith(".docx"):  # control for the report below: pretend the file came back changed
                want += b"x"
            readback = now_c == 200 and same(f["name"], now, want)
            good = c == 200 and r[0] == 200 and set(before) <= set(after) and (len(after) == len(before) + 1 or (f["name"].endswith(".kanban") and len(after) == len(before))) and readback
            bad += not good
            if not good:
                print(f"   {tag} {p.username} {f['name']}: open {c}, save {r[0]} {str(r[1])[:80]}, versions {len(before)} -> {len(after)}, read back (status {now_c}) as written: {readback}", flush=True)
                if not readback:
                    miss_report(api, f, tag, p.username, want, raw, before, c, r, now_c, now, box)
    check(bad == 0 and done, f"{tag}: {len(done)} files open and save once, earlier versions kept")


def scan_log(box, tag):
    lines = box.log().splitlines()
    new, box.scanned = lines[box.scanned:], len(lines)
    text = "\n".join(new)
    bad = []
    for line in new:
        if LOG_BAD.search(line):
            why = next((r for rx, r in LOG_KNOWN if re.search(rx, line)), None)
            print(f"   log {'known' if why else 'FAULT'}: {line[:160]}" + (f"   [{why}]" if why else ""), flush=True)
            if not why:
                bad.append(line)
    check(not bad, f"{tag}: log has no unexplained error or warning ({len(new)} new lines)")
    m = re.search(r"Starbase server ([^:]+):", text)
    info(f"{tag}: server says {m.group(0) if m else '(no version line)'}")


# ---------------------------------------------------------------- scenarios
def scenario(kind, old, new, back, ph_dir):
    print(f"\n===== scenario: {kind} ({old} -> {new}{', then back' if back else ''}) =====", flush=True)
    pw = {k: secrets.token_urlsafe(12) for k in ("owner", "second", "second2", "third", "link")}
    box = None
    try:
        box = Box(kind)
        box.run(old)
        scan_log(box, "old start")
        people, facts = seed(box, pw, ph_dir)
        S0 = {p.username: record(p, facts, facts["links"]) for p in people}
        info(f"recorded with {old}: " + ", ".join(f"{u} {len(flat(s))} values" for u, s in S0.items()))
        audit(people, S0, facts)
        if kind == "kill":  # a save right before the power goes
            fid = facts["files"]["data é.csv"]
            people[0].api.ok("PUT", f"api/files/{fid}", b"last,words\n1,2\n", "text/csv", {"If-Match": "*"})
            S0 = {p.username: record(p, facts, facts["links"]) for p in people}
        tampered = {}
        if kind == "control":  # change a file behind the recording's back, take a share away
            o = people[0].api
            tampered["file"] = facts["files"]["notes \U0001F4DD.md"]
            time.sleep(1.1)
            save(o, tampered["file"], b"changed behind its back\n", "x.md")
            tampered["share"] = facts["files"]["Q1 budget é.xlsx"]
            o.ok("POST", f"api/files/{tampered['share']}/sharing", {"people": {"uptest-second": "remove"}})
        t0 = time.time()
        box.stop_kill() if kind == "kill" else box.stop_clean()
        t1 = time.time()
        up = box.run(new)
        check(up is not None, f"new image {new} starts on the old folder")
        if up is None:
            print(box.log()[-1500:])
            return
        info(f"server away {up - t0:.1f} s (stop {t1 - t0:.1f} s, start to answering {up - t1:.1f} s)")
        scan_log(box, "new start")
        # old sign-ins
        for p in people:
            c = p.api.call("GET", "api/files")[0]
            info(f"old browser session of {p.username} after the update: {'still signed in' if c == 200 else f'status {c}'}")
        S1, faults, total = {}, [], 0
        for p in people:
            S1[p.username] = record(p, facts, facts["links"])  # fresh sign-in, two-step included
            f, n = compare(p.username, S0[p.username], S1[p.username], EXPECTED_UPDATE, "update")
            faults += f
            total += n
        info(f"every account signed in again for the recording (password; two-step code for {people[2].username}); a refused sign-in stops the run")
        if kind == "control":
            paths = " ".join(p for p, _, _ in faults)
            seen_file = tampered["file"] in paths or "notes \U0001F4DD.md" in paths
            seen_share = any("sharing" in p and "Q1 budget" in p for p, _, _ in faults)
            check(seen_file and seen_share, f"control: the comparison names the changed file ({seen_file}) and the removed share ({seen_share})")
            return
        check(not faults, f"{kind}: {total} recorded values identical or expected, no unexplained difference")
        if kind == "clean":  # a backup code of the two-step account still works
            code = people[2].backup[0]
            c = Api(box.base).call("POST", "api/login", {"username": people[2].username, "password": people[2].password, "code": code})[0]
            check(c == 200, "a two-step backup code made before the update still signs in")
        save_once(people, "after update", box)
        scan_log(box, "after update, end")
        S2 = {p.username: record(p, facts, facts["links"]) for p in people}
        if back:
            box.stop_clean()
            t0 = time.time()
            up = box.run(old)
            print(f"-- BACK: {old} started again on the folder the new one used", flush=True)
            if up is None:
                NOTES.append("back: old image did not start; log: " + box.log()[-600:].replace("\n", " | "))
                print(box.log()[-1500:])
                check(False, "going back: the old image starts on the folder")
                return
            info(f"back: old image answering after {up - t0:.1f} s")
            scan_log(box, "back start")
            for p in people:
                f, n = compare(p.username, S2[p.username], record(p, facts, facts["links"]), EXPECTED_BACK, "back")
                NOTES.append(f"back {p.username}: {len(f)} differences of {n}")
            save_once(people, "after going back", box)
            scan_log(box, "back, end")
    finally:
        if box and not ARGS.keep:
            box.drop()


def main():
    global ARGS
    ap = argparse.ArgumentParser()
    ap.add_argument("old")
    ap.add_argument("new")
    ap.add_argument("--back", action="store_true", help="also start the old image again after the update")
    ap.add_argument("--control", action="store_true", help="only prove the comparison can fail")
    ap.add_argument("--kill-only", type=int, metavar="N", help="only the kill scenario, up to N times, stop at the first FAIL")
    ap.add_argument("--keep", action="store_true", help="leave containers and folders")
    ARGS = ap.parse_args()
    if ARGS.kill_only is not None and ARGS.kill_only < 1:
        ap.error("--kill-only needs a number of 1 or more")

    def stop(signum, frame):  # SIGTERM and SIGHUP clean up like Ctrl+C
        raise KeyboardInterrupt(f"signal {signum}")
    for sg in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sg, stop)
    import tempfile
    with tempfile.TemporaryDirectory() as ph:
        fixtures.photos(ph, "dates")
        fixtures.docs(ph)
        fixtures.sheet(ph)
        kinds = ["control"] if ARGS.control else ["kill"] * ARGS.kill_only if ARGS.kill_only else ["clean", "kill"]
        ran = 0
        for k in kinds:
            ran += 1
            scenario(k, ARGS.old, ARGS.new, ARGS.back and k == "clean", ph)
            if ARGS.kill_only and FAILS:
                break
    print("\nNOTES:\n  " + "\n  ".join(NOTES) if NOTES else "")
    if not ran or not CHECKS[0]:
        print("\nNOTHING WAS CHECKED: no scenario ran, so there is no result")
        sys.exit(2)
    print(f"\n{len(FAILS)} FAIL" if FAILS else "\nall PASS")
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
