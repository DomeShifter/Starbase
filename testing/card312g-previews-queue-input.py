#!/usr/bin/env python3
"""Card 312: going from Photos > Duplicates to All photos must not wait behind the "what would Keep do" requests.

Real clicks, with 100 groups of identical pictures. The browser talks to the test server through a small HTTP/1.1 proxy
in this script that answers the previews one by one, 0.25 s each (as a large library on a network drive does), and
passes everything else on at once. So the browser's own limit of connections per server is the real one.
Per run: open Duplicates, 1 s later click All photos. Printed per run ('M {json}') and as medians:
  months_wait  ms the months request waited in the browser and on the way until the proxy got it, from the click
  full         ms from the click until every picture on screen is drawn
  out          the most previews out at once, `after` = previews that arrived after the click
Also the same from Albums (no previews): the control.
Checks: at most 2 previews out at once; the months request arrives within 1 s of the click; none arrives after it.
Run: SLOT=<slot> SB_CARD=312 SBK_BROWSER=firefox starbase-browser-kit run s312g testing/card312g-previews-queue-input.py [--runs 6]
"""
import argparse
import http.client
import io
import json
import os
import random
import statistics
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import quote, urlparse

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
GROUPS = 100

LOG, LOCK, ONE = [], threading.Lock(), threading.Lock()
STATE = {"out": 0, "most": 0, "slow": 0.25}


class Proxy(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    up = None

    def log_message(self, *a):
        pass

    def go(self):
        preview = self.path.startswith("/api/photos/duplicates/preview")
        with LOCK:
            LOG.append((time.time() * 1000, self.path))
            if preview:
                STATE["out"] += 1
                STATE["most"] = max(STATE["most"], STATE["out"])
        try:
            self.forward(preview)
        except (BrokenPipeError, ConnectionResetError):
            self.close_connection = True
        finally:
            if preview:
                with LOCK:
                    STATE["out"] -= 1

    def forward(self, preview):
        body = self.rfile.read(int(self.headers.get("content-length") or 0))
        if preview:
            with ONE:
                time.sleep(STATE["slow"])
        c = http.client.HTTPConnection(self.up.hostname, self.up.port, timeout=300)
        head = {k: v for k, v in self.headers.items() if k.lower() not in ("host", "connection", "upgrade")}
        head["Host"] = self.headers["host"]
        c.request(self.command, self.path, body=body or None, headers=head)
        r = c.getresponse()
        size = r.getheader("content-length")
        bare = self.command == "HEAD" or r.status in (204, 304)
        self.send_response(r.status)
        for k, v in r.getheaders():
            if k.lower() not in ("connection", "transfer-encoding", "date", "server"):
                self.send_header(k, v)
        if size is None and not bare:
            self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        while not bare:
            d = r.read1(65536)
            if not d:
                break
            self.wfile.write(d if size is not None else b"%x\r\n%s\r\n" % (len(d), d))
            self.wfile.flush()
        if size is None and not bare:
            self.wfile.write(b"0\r\n\r\n")
        c.close()

    do_GET = do_POST = do_PUT = do_DELETE = do_PATCH = do_HEAD = go


def jpg(seed):
    from PIL import Image, ImageDraw
    r = random.Random(seed)
    img = Image.new("RGB", (900, 600), tuple(r.randrange(256) for _ in range(3)))
    d = ImageDraw.Draw(img)
    for _ in range(30):
        x, y = r.randrange(800), r.randrange(500)
        d.ellipse([x, y, x + r.randrange(40, 200), y + r.randrange(40, 200)], fill=tuple(r.randrange(256) for _ in range(3)))
    b = io.BytesIO()
    img.save(b, "JPEG", quality=85)
    return b.getvalue()


def api(s, method, url, **kw):
    r = getattr(s.ctx.request, method)(s.base + url, **kw)
    return r.status, (r.json() if r.status < 300 and "json" in (r.headers.get("content-type") or "") else {})


def groups(s):
    return api(s, "get", "/api/photos/duplicates")[1].get("total") or 0


def seed(s):
    s.sign_in("ada")
    if groups(s) >= GROUPS:
        return
    paths = []
    for k in ("One", "Two", "Wall"):
        st, j = api(s, "post", f"/api/folders?path=ada&name={quote(s.unique('Q312 ' + k))}")
        assert st in (200, 201), f"folder {k}: {st}"
        paths.append(j["path"])
    todo = [(p, f"q{g}.jpg", f"g{g}") for g in range(GROUPS) for p in paths[:2]] + [(paths[2], f"w{i}.jpg", f"w{i}") for i in range(80)]
    for p, name, what in todo:
        st, _ = api(s, "post", f"/api/files?folder={quote(p)}&name={name}&as_is=1", data=jpg(what), headers={"content-type": "application/octet-stream"})
        assert st in (200, 201), f"upload {name}: {st}"
    api(s, "post", "/api/photos/enable?folder=ada")
    end = time.time() + 900
    while groups(s) < GROUPS:
        if time.time() > end:
            raise U.SetupError(f"only {groups(s)} groups after 900 s")
        time.sleep(5)


def wall(s):
    """(is All photos open, pictures drawn on screen in the last frame)"""
    p = s.snapshot("home.photos") or {}
    return p.get("pageTitle") == "All photos", (p.get("textures") or {}).get("onscreen", 0)


def one(browser, base, start):
    """A fresh browser: open `start`, 1 s later click All photos. Returns the numbers of this run."""
    with Session(browser, base=base, theme="dark", outdir=os.environ.get("SBK_SHOTS", "shots")) as s:
        with U.setup_phase(f"open {start}"):
            s.sign_in("ada")
            s.open("drive")
            s.hook("home:photos", on=True)
            assert s.wait_for(lambda: f"photos:menu:view:{start}" in U.targets(s.pg), secs=30), "the side menu"
            time.sleep(1.5)
            with LOCK:
                LOG.clear()
                STATE["most"] = 0
            s.click_text(f"photos:menu:view:{start}")
            if start == "duplicates":
                assert s.wait_for(lambda: any("duplicates/preview" in p for _, p in LOG), secs=30, every=0.05), "no preview was asked for"
            x, y = U.targets(s.pg)["photos:menu:view:all"][:2]
            s.pg.mouse.move(x, y)
            time.sleep(1)
        with LOCK:
            still = STATE["out"]
        click = time.time() * 1000
        s.pg.mouse.click(x, y)
        seen, end = [], time.time() + 60
        while time.time() < end:  # until the months were asked for and the wall has not changed for 2 s
            seen.append((time.time() * 1000 - click, *wall(s)))
            with LOCK:
                asked = [t - click for t, p in LOG if t >= click and "months=1" in p]
            late = [n for t, on, n in seen if on and t > seen[-1][0] - 2000]
            if asked and seen[-1][0] > asked[0] + 2500 and late and late[0] and len(set(late)) == 1:
                break
            time.sleep(0.03)
        with LOCK:
            log = list(LOG)
        months = [t - click for t, p in log if t >= click and "months=1" in p]
        k = seen[-1][2]
        if not months or not k or not seen[-1][1]:
            raise U.SetupError(f"nothing to measure: months {len(months)}, last {seen[-1]}")
        full = next(t for i, (t, on, n) in enumerate(seen) if t > months[0] and all(o and m == k for _, o, m in seen[i:]))
        s.shot(f"q312-{browser}-{start}")
        return {"browser": browser, "from": start, "months_wait": round(months[0]), "full": round(full), "on_screen": k,
                "out": STATE["most"], "out_at_click": still, "before": sum(1 for t, p in log if t < click and "/preview" in p), "after": sum(1 for t, p in log if t >= click and "/preview" in p)}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--browser", choices=("chromium", "firefox"), default=os.environ.get("SBK_BROWSER") or "chromium")
    ap.add_argument("--runs", type=int, default=6)
    ap.add_argument("--label", default="")
    ap.add_argument("--slow", type=float, default=0.25, help="seconds per preview; 6 keeps two out while All photos is clicked")
    a = ap.parse_args()
    STATE["slow"] = a.slow
    browser = a.browser
    Proxy.up = urlparse(os.environ["SBK_BASE"])
    srv = ThreadingHTTPServer(("127.0.0.1", 0), Proxy)
    srv.daemon_threads = True
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{srv.server_port}"
    with U.setup_phase("seed 100 groups"):
        with Session(browser, base=os.environ["SBK_BASE"], theme="dark") as s:
            seed(s)
    got = {"duplicates": [], "albums": []}
    for i in range(a.runs):
        for start in got:
            m = one(browser, base, start)
            got[start].append(m)
            print("M " + json.dumps({"label": a.label, **m}), flush=True)
    wrong = 0
    for start, ms in got.items():
        for k in ("months_wait", "full"):
            v = sorted(m[k] for m in ms)
            print(f"SUMMARY {a.label} [{browser}] from {start}: {k} median {statistics.median(v):.0f} ms ({v[0]} to {v[-1]}), {len(v)} runs", flush=True)
    d = got["duplicates"]
    for ok, what in [
        (max(m["out"] for m in d) <= 2, f"at most 2 previews out at once: {[m['out'] for m in d]}"),
        (all(m["after"] == 0 for m in d), f"no preview is sent after the page is left: {[m['after'] for m in d]}"),
        (max(m["months_wait"] for m in d) < 1000, f"the months request does not wait: {[m['months_wait'] for m in d]} ms"),
    ]:
        print(("PASS " if ok else "FAIL ") + f"[{browser}] {what}", flush=True)
        wrong += not ok
    sys.exit(1 if wrong else 0)


main()
