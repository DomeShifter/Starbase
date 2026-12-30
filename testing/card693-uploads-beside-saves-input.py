#!/usr/bin/env python3
"""Card 693: a document is saved at once while others upload over a slow line. Real page, real uploads.
  SB_BROWSER_MEM=6G starbase-browser-kit run b693u testing/card693-uploads-beside-saves-input.py [firefox] [measure]
"measure": only step 1 and 2, no limit on the time of a save (for the version before the change).
1 Cleo has a document open. Ada's Drive page uploads three films of 60 MB over a slow line (New > Upload file), Bob's
  phone sends two photos of 8 MB at a time over a line as slow. Cleo types three times: how long each save takes,
  beside three saves with nobody uploading.
2 The line gets fast: the three films arrive whole, none failed.
3 Eight phones on a very slow line have all the upload places. Ada adds three photos of 3 MB: her page waits, asks
  again and shows none as failed. The phones stop: the photos arrive whole.
The slow line is a small relay in this script between the browser and the server; everything else is real."""
import hashlib, http.client, json, os, secrets, socket, statistics, sys, tempfile, threading, time
from urllib.parse import quote, urlparse
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
MB = 1024 * 1024
SLOW = 100 * 1024     # bytes a second for each connection: 8 MB takes about 80 s
VERY_SLOW = 12 * 1024  # 8 MB takes about eleven minutes
AT_ONCE = 5.0         # seconds a save may take while others upload
FAILS = []


def check(ok, what, detail=""):
    print(("PASS " if ok else "FAIL ") + what + ("" if ok or detail == "" else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        FAILS.append(what)
    return ok


class Line:
    """A relay on this machine to the server. What the browser sends goes on at `rate` bytes a second for
    each connection (None: as fast as it comes); what the server answers is not slowed."""

    def __init__(self, base, rate):
        u = urlparse(base)
        self.to, self.rate = (u.hostname, u.port or 80), rate
        self.ear = socket.create_server(("127.0.0.1", 0))
        self.base = f"http://localhost:{self.ear.getsockname()[1]}"
        threading.Thread(target=self.listen, daemon=True).start()

    def listen(self):
        while True:
            try:
                here, _ = self.ear.accept()
                there = socket.create_connection(self.to)
            except OSError:
                return
            threading.Thread(target=self.carry, args=(here, there, True), daemon=True).start()
            threading.Thread(target=self.carry, args=(there, here, False), daemon=True).start()

    def carry(self, a, b, slowed):
        try:
            while part := a.recv(16 * 1024):
                b.sendall(part)
                if slowed and self.rate and len(part) > 2048:  # a question of a few words is not what takes long
                    time.sleep(len(part) / self.rate)
            b.shutdown(socket.SHUT_WR)
        except OSError:
            for s in (a, b):
                try:
                    s.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass


class Phone(threading.Thread):
    """Sends files of 8 MB one after another at `rate` until told to stop."""

    def __init__(self, base, cookie, folder, name, rate):
        super().__init__(daemon=True)
        self.u, self.cookie, self.folder, self.what, self.rate = urlparse(base), cookie, folder, name, rate
        self.over, self.sent, self.answers = threading.Event(), 0, []

    def body(self):
        left, part = 8 * MB, 8 * 1024
        while left and not self.over.is_set():
            yield b"p" * part
            left -= part
            self.sent += part
            time.sleep(part / self.rate)
        if left:
            raise OSError("stopped")

    def run(self):
        n = 0
        while not self.over.is_set():
            n += 1
            h = http.client.HTTPConnection(self.u.hostname, self.u.port, timeout=1200)
            try:
                h.request("POST", f"/api/files?folder={quote(self.folder)}&name={self.what}-{n}.bin&as_is=1", self.body(),
                          {"Cookie": self.cookie, "Content-Length": str(8 * MB), "Content-Type": "application/octet-stream"}, encode_chunked=False)
                self.answers.append(h.getresponse().status)
            except OSError as e:
                self.answers.append(type(e).__name__)
            finally:
                h.close()
            self.over.wait(1)


def found(v, name):
    """The entry with this name anywhere in the server's list."""
    if isinstance(v, dict):
        if v.get("name") == name and "id" in v:
            return v
        v = list(v.values())
    return next((f for x in v if (f := found(x, name))), None) if isinstance(v, list) else None


def main(browser, measure):
    tag = browser
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots")) as s, tempfile.TemporaryDirectory() as disk:
        ada_ctx = s.ctx

        def files(what, n, size):
            out = {}
            for i in range(n):
                name = s.unique(f"{what}{i}") + ".bin"
                body = os.urandom(size)
                with open(os.path.join(disk, name), "wb") as f:
                    f.write(body)
                out[name] = hashlib.sha256(body).hexdigest()
            return out

        with s.setup():
            s.sign_in("ada")
            pw = secrets.token_hex(12)  # throwaway account on the test server
            cleo = "cleo" + secrets.token_hex(3)
            r = ada_ctx.request.post(f"{s.base}/api/users", data=json.dumps({"username": cleo, "name": "Cleo", "password": pw}), headers={"content-type": "application/json"})
            assert r.status in (200, 201), f"account: {r.status}"
            r = ada_ctx.request.post(f"{s.base}/api/folders?path=ada&name={s.unique('Box')}")
            assert r.status in (200, 201), f"folder: {r.status} {r.text()[:200]}"
            box = r.json()["path"]
            bob = s.b.new_context()
            r = bob.request.post(f"{s.base}/api/login", data=json.dumps({"username": "bob", "password": "bobspassword"}), headers={"content-type": "application/json"})
            assert r.status == 200, f"bob: {r.status}"
            bobs = "; ".join(f"{c['name']}={c['value']}" for c in bob.cookies())

            # Cleo's window first, over the server's own address.
            base = s.base
            s.ctx = s.b.new_context(viewport={"width": 1280, "height": 800})
            s.pg.close()
            s.pg = s.ctx.new_page()
            s.sign_in(cleo, pw)
            s.open("docs")
            cleo_pg = s.pg
            puts = {}
            cleo_pg.on("request", lambda q: puts.setdefault(q, [time.monotonic(), None]) if q.method == "PUT" and "/api/files/" in q.url else None)
            cleo_pg.on("requestfinished", lambda q: puts[q].__setitem__(1, time.monotonic()) if q in puts else None)

        def doc():
            x = json.loads(cleo_pg.evaluate("stardocs.wait(stardocs.state())")).get("ok") or {}
            return {**x, **(x.get("shell") or {})}

        def save(words):
            """Cleo types; (seconds of the save's request, seconds from the last key to "saved")."""
            before = len(puts)
            box_ = (doc().get("pageRects") or [[200, 150, 800, 400]])[0]
            cleo_pg.mouse.click(box_[0] + box_[2] / 2, box_[1] + 120)
            cleo_pg.keyboard.press("Control+End")
            cleo_pg.keyboard.type(words, delay=20)
            t = time.monotonic()
            until = t + 400
            while time.monotonic() < until:
                mine = list(puts.values())[before:]
                if mine and all(end for _, end in mine) and doc().get("saved") == "saved":
                    return max(end - begin for begin, end in mine), time.monotonic() - t
                cleo_pg.wait_for_timeout(50)
            raise AssertionError(f"no save within 400 s: {doc().get('saved')}, {len(puts) - before} begun")

        def ada_page(line):
            """Ada's Drive, over `line`, in her folder."""
            s.ctx, s.base, s.user = ada_ctx, line.base, "ada"
            s.pg = s.ctx.new_page()
            s.open("drive", path=f"/?test&dir={quote(box)}")
            s.need(s.wait_for(lambda: "New" in (s.snapshot("targets") or {}), 90), "the folder is open")
            time.sleep(2)
            return s.pg

        def up():
            return s.snapshot("home.uploads") or {}

        def arrived(want, step):
            tree = ada_ctx.request.get(f"{base}/api/files").json()
            for name, sha in want.items():
                at = found(tree, name)
                got = at and hashlib.sha256(ada_ctx.request.get(f"{base}/api/files/{at['id']}").body()).hexdigest()
                check(got == sha, f"{tag} {step}: {name.split('-')[0]} is there, byte for byte", at or "not in the list")

        # 1
        save("warm")
        alone = [save(f" alone{n}") for n in range(3)]
        line = Line(base, SLOW)
        films = files("film", 3, 60 * MB)
        ada_page(line)
        s.upload([os.path.join(disk, n) for n in films], target="Upload file", opener="New", expect_request="api/files")
        phones = [Phone(base, bobs, "bob", s.unique(f"phone{n}"), SLOW) for n in range(2)]
        for p in phones:
            p.start()
        s.need(s.wait_for(lambda: all(p.sent for p in phones) and "sending" in json.dumps(up()), 60), "both send")
        time.sleep(5)
        beside = [save(f" beside{n}") for n in range(3)]
        s.need(up().get("done") == 0 and up().get("busy"), "the films were still under way after the three saves")
        for what, one in (("nobody uploads", alone), ("others upload", beside)):
            print(f"TIME [{tag}] {what}: the save itself {[round(a, 2) for a, _ in one]} s, median {statistics.median(a for a, _ in one):.2f}; "
                  f"from the last key to \"saved\" {[round(b, 2) for _, b in one]} s", flush=True)
        if not measure:
            check(max(a for a, _ in beside) < AT_ONCE, f"{tag} 1: each save goes at once while others upload", beside)
        s.shot(f"693-{tag}-1-uploading")

        # 2
        for p in phones:
            p.over.set()
        line.rate = None
        s.wait_for(lambda: up().get("done") == 3, 240)
        check((up().get("done"), up().get("failed")) == (3, 0), f"{tag} 2: three films done, none failed", up())
        arrived(films, 2)
        if measure:
            return

        # 3
        phones = [Phone(base, bobs, "bob", s.unique(f"slow{n}"), VERY_SLOW) for n in range(8)]
        for p in phones:
            p.start()
        s.need(s.wait_for(lambda: ada_ctx.request.get(f"{base}/api/files/uploads").json().get("busy") is True, 30), "all upload places are taken")
        photos = files("photo", 3, 3 * MB)
        s.pg.close()
        pg = ada_page(line)
        refused = []
        pg.on("response", lambda r: refused.append(r.status) if r.status in (503, 504) else None)
        pg.on("requestfailed", lambda q: refused.append("cut off") if "as_is=1" in q.url else None)
        s.upload([os.path.join(disk, n) for n in photos], target="Upload file", opener="New", expect_request="api/files")
        pg.wait_for_timeout(120_000)
        print(f"INFO [{tag}] refused or cut off in two minutes: {refused}; the bar: {up().get('waits_for')!r}", flush=True)
        check(bool(refused), f"{tag} 3: the server sent the photos away at least once (else this step shows nothing)")
        check((up().get("failed"), up().get("done")) == (0, 0), f"{tag} 3: none failed, all still to come", up())
        s.shot(f"693-{tag}-3-waiting")
        for p in phones:
            p.over.set()
        s.wait_for(lambda: up().get("done") == 3, 120)
        check((up().get("done"), up().get("failed")) == (3, 0), f"{tag} 3: then the photos are done by themselves", up())
        arrived(photos, 3)


if __name__ == "__main__":
    a = sys.argv[1:]
    main("firefox" if "firefox" in a else (os.environ.get("SBK_BROWSER") or "chromium"), "measure" in a)
    print(f"{len(FAILS)} failed", flush=True)
    sys.exit(1 if FAILS else 0)
