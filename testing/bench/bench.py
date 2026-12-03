#!/usr/bin/env python3
"""Big-library bench: times the main server jobs against the fake library (card 190).

Runs ON the build box next to a test server started by run-bench.sh, never against production:
the server must be a local test container (`sstestN`) that has the bench library mounted.

    python3 -I bench.py --container sstest20 --port 3120 --size 18k [--runs 5] [--accept]

One line per measure: size, measure, median, p95, baseline, delta, PASS/FAIL. A measure FAILS when
its median is more than 30% worse than the stored baseline for the same size and box, or when it
compared 0 items (an empty list proves nothing). `--accept` stores this run as the new baseline:
only after a deliberate change.
"""
import argparse
import gzip
import http.cookiejar
import json
import os
import re
import statistics
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
BENCH_ROOT = "/srv/bench-share"
TOLERANCE = 0.30
BENCH_USER, OTHER_USER = "bench", "bench2"
LIBRARY_FOLDER = "Pictures"  # where the library appears in the bench account's files


class Refused(SystemExit):
    pass


# ---------- pure logic (unit tested) ----------

def month_files(listing, folder):
    """How many files the whole-tree Drive list holds directly in `folder`."""
    return sum(1 for f in (listing or {}).get("files", []) if f.get("folder") == folder)


def guard(container, base, lib, mounts):
    """Refuse anything but a local test container that has the bench library mounted."""
    if not re.fullmatch(r"sstest\d+", container or ""):
        raise Refused(f"refused: {container!r} is not a test server container")
    host = urllib.parse.urlparse(base).hostname
    if host not in ("127.0.0.1", "localhost"):
        raise Refused(f"refused: {base} is not a server on this box")
    real = os.path.realpath(lib)
    if not real.startswith(BENCH_ROOT + "/"):
        raise Refused(f"refused: {lib} is not inside the bench share")
    if real not in [os.path.realpath(m) for m in mounts]:
        raise Refused(f"refused: {container} does not have {lib} mounted")


def p95(xs):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, round(0.95 * (len(xs) - 1)))]


def judge(size, box, name, samples, items, budgets):
    """One result row. Lower is better for every measure (ms, bytes, MB)."""
    med = statistics.median(samples)
    base = budgets.get(f"{size}/{box}/{name}", {}).get("median")
    row = {"size": size, "measure": name, "median": med, "p95": p95(samples), "items": items,
           "baseline": base, "delta": None, "result": "PASS"}
    if not items:
        row["result"] = "FAIL (0 items)"
    elif base:
        row["delta"] = (med - base) / base
        if row["delta"] > TOLERANCE:
            row["result"] = "FAIL (>30% worse)"
    else:
        row["result"] = "NEW (no baseline)"
    return row


def accept(rows, box, budgets, commit, day):
    for r in rows:
        if not r["result"].startswith("FAIL (0"):
            budgets[f"{r['size']}/{box}/{r['measure']}"] = {"median": r["median"], "date": day, "commit": commit}
    return budgets


def table(rows):
    fmt = lambda v: "-" if v is None else (f"{v:+.0%}" if isinstance(v, float) and abs(v) < 10 else f"{v:,.0f}")
    lines = ["size  measure                         median        p95   baseline   delta  result"]
    for r in rows:
        lines.append(f"{r['size']:<5} {r['measure']:<30} {fmt(r['median']):>8} {fmt(r['p95']):>10} "
                     f"{fmt(r['baseline']):>10} {fmt(r['delta']):>7}  {r['result']}")
    return "\n".join(lines)


# ---------- talking to the server ----------

class Client:
    def __init__(self, base):
        self.base = base.rstrip("/")
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def call(self, method, path, body=None, gz=False):
        h = {"Content-Type": "application/json"}
        if gz:
            h["Accept-Encoding"] = "gzip" if gz is True else gz
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.base + path, data=data, method=method, headers=h)
        t = time.perf_counter()
        try:
            with self.op.open(req, timeout=600) as r:
                raw, status, enc = r.read(), r.status, r.headers.get("Content-Encoding")
        except urllib.error.HTTPError as e:
            raw, status, enc = e.read(), e.code, None
        ms = (time.perf_counter() - t) * 1000
        wire = len(raw)
        if enc == "gzip":
            raw = gzip.decompress(raw)
        try:
            js = json.loads(raw) if raw else None
        except ValueError:
            js = None
        return status, js, ms, len(raw), wire

    def raw(self, method, path, data, headers=None):
        """A request with a raw body (file saves): (status, json, ms)."""
        req = urllib.request.Request(self.base + path, data=data, method=method, headers=headers or {})
        t = time.perf_counter()
        try:
            with self.op.open(req, timeout=600) as r:
                body, status = r.read(), r.status
        except urllib.error.HTTPError as e:
            body, status = e.read(), e.code
        ms = (time.perf_counter() - t) * 1000
        try:
            return status, json.loads(body), ms
        except ValueError:
            return status, None, ms

    def login(self, user, pw):
        s, _, _, _, _ = self.call("POST", "/api/login", {"username": user, "password": pw})
        if s != 200:
            raise SystemExit(f"login {user} failed: {s}")


def rss_mb(container):
    """(current, peak) memory of the server process, MB."""
    pid = subprocess.run(["docker", "inspect", "-f", "{{.State.Pid}}", container], capture_output=True, text=True).stdout.strip()
    got = {}
    for line in open(f"/proc/{pid}/status"):
        k, _, v = line.partition(":")
        if k in ("VmRSS", "VmHWM"):
            got[k] = int(v.split()[0]) / 1024
    return got.get("VmRSS", 0), got.get("VmHWM", 0)


def cpu_ms(container):
    """CPU time (user + system) the server process has used so far, ms."""
    pid = subprocess.run(["docker", "inspect", "-f", "{{.State.Pid}}", container], capture_output=True, text=True).stdout.strip()
    f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(f[11]) + int(f[12])) * 1000 / os.sysconf("SC_CLK_TCK")


def mounts_of(container):
    out = subprocess.run(["docker", "inspect", "-f", "{{json .Mounts}}", container], capture_output=True, text=True).stdout
    return [m["Source"] for m in json.loads(out or "[]")]


def setup_accounts(base, pw):
    """The bench account owns the library; a second account with no shares is the 'other user'."""
    own = Client(base)
    own.login("ada", "adapassword")
    for u in (BENCH_USER, OTHER_USER):
        s, _, _, _, _ = own.call("POST", "/api/users", {"username": u, "name": u, "password": pw})
        if s not in (200, 201):  # never delete-and-recreate: deleting the account could remove its files (the library)
            raise SystemExit(f"cannot create {u} ({s}): run the bench on a fresh test server")
    me, other = Client(base), Client(base)
    me.login(BENCH_USER, pw)
    other.login(OTHER_USER, pw)
    return own, me, other


def log(msg):
    """A timestamped progress line (the detached run's log is read while it runs)."""
    print(time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()) + " " + msg, flush=True)


def server_cpu_s(container):
    """CPU seconds the server process has used so far (user + system, all threads)."""
    pid = subprocess.run(["docker", "inspect", "-f", "{{.State.Pid}}", container], capture_output=True, text=True).stdout.strip()
    try:
        f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
        return (int(f[11]) + int(f[12])) / os.sysconf("SC_CLK_TCK")
    except (OSError, ValueError, IndexError):
        return 0.0


class Stall:
    """Progress-based timeout: a wait fails only when nothing moved for `stall_s` (default 10 min), not
    after a fixed time, so a big library that is slow but moving is never cut off. "Moved" = the
    observed state changed, or the server burned at least `busy_cpu` of a core since the last check
    (a rescan of unchanged files shows no count change but keeps the server busy).
    `hard_s` is a last-resort cap far above any honest run."""

    def __init__(self, stall_s=600, hard_s=6 * 3600, busy_cpu=0.2, now=time.monotonic):
        self.stall_s, self.hard_s, self.busy_cpu, self.now = stall_s, hard_s, busy_cpu, now
        self.t0 = self.last_move = self.last_check = now()
        self.state = self.cpu = None

    def check(self, state, cpu_s):
        """Record one sample; returns None while fine, else the reason to give up."""
        t = self.now()
        dt = max(t - self.last_check, 1e-9)
        moved = state != self.state or (self.cpu is not None and (cpu_s - self.cpu) / dt >= self.busy_cpu)
        if moved:
            self.last_move = t
        self.state, self.cpu, self.last_check = state, cpu_s, t
        if t - self.t0 > self.hard_s:
            return f"still not done after {t - self.t0:.0f}s (hard cap)"
        if t - self.last_move > self.stall_s:
            return f"no progress for {t - self.last_move:.0f}s (stuck at {state})"
        return None


def rate_per_min(n0, n1, seconds):
    return 0.0 if seconds <= 0 else (n1 - n0) * 60.0 / seconds


def wait_indexed(me, container, want, stall_s, hard_s):
    """Turn Photos on for the library and wait until every picture and video is indexed (not pending).
    Logs pictures/minute every minute; fails only when the count stops moving for stall_s."""
    t0 = time.perf_counter()
    s, js, _, _, _ = me.call("POST", "/api/photos/enable?folder=" + urllib.parse.quote(f"{BENCH_USER}/{LIBRARY_FOLDER}"))
    if s != 200:
        raise SystemExit(f"enable Photos failed: {s} {js}")
    st, n, waiting, shown, shown_n = Stall(stall_s, hard_s), 0, 0, t0, 0
    while True:
        _, js, _, _, _ = me.call("GET", "/api/photos?all=1")
        n, waiting = len((js or {}).get("photos", [])), (js or {}).get("waiting", 0)
        if n >= want and not waiting:
            log(f"B25 index done: {n} of {want} in {time.perf_counter() - t0:.0f}s")
            return (time.perf_counter() - t0) * 1000, n
        now = time.perf_counter()
        if now - shown >= 60:
            done = n - waiting  # listed AND finished (pictures appear at once, then "waiting" drains)
            log(f"B25 index: {n} of {want} listed, {waiting} waiting, {rate_per_min(shown_n, done, now - shown):.0f} "
                f"pictures/min done (avg {rate_per_min(0, done, now - t0):.0f}), server cpu {server_cpu_s(container):.0f}s")
            shown, shown_n = now, done
        why = st.check((n, waiting), server_cpu_s(container))
        if why:
            raise SystemExit(f"index: {why}: {n} of {want}, {waiting} waiting")
        time.sleep(5)


def wait_scan(me, container, stall_s, hard_s):
    """'Scan now' and wait for it. Done = busy false. (`queued` in the reply is how many folders the
    run asked for, it never drops to 0, so it is not a done signal: the 2026-12-02 18k run waited on
    it for an hour.)"""
    s, js, _, _, _ = me.call("POST", "/api/photos/scan")
    for _ in range(40):  # one "Scan now" per 30 s per person: a quick previous run gets 429, wait it out
        if s != 429:
            break
        time.sleep(1)
        s, js, _, _, _ = me.call("POST", "/api/photos/scan")
    t0 = time.perf_counter()
    if s != 200:
        raise SystemExit(f"scan failed: {s} {js}")
    time.sleep(0.5)
    st, shown = Stall(stall_s, hard_s), t0
    while True:
        _, js, _, _, _ = me.call("GET", "/api/photos/scan")
        js = js or {}
        if js and not js.get("busy"):
            return (time.perf_counter() - t0) * 1000
        if time.perf_counter() - shown >= 60:
            log(f"B22 rescan busy {time.perf_counter() - t0:.0f}s: new {js.get('photos_new')}, "
                f"thumbs waiting {js.get('thumbs_waiting')}, server cpu {server_cpu_s(container):.0f}s")
            shown = time.perf_counter()
        why = st.check((js.get("photos_new"), js.get("thumbs_waiting")), server_cpu_s(container))
        if why:
            raise SystemExit(f"rescan: {why}")
        time.sleep(1)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--container", required=True)
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--size", default="18k")
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--box", default="ct105", help="baselines are per box")
    ap.add_argument("--budgets", default=os.path.join(HERE, "budgets.json"))
    ap.add_argument("--out", default="bench-result.json")
    ap.add_argument("--commit", default="unknown")
    ap.add_argument("--accept", action="store_true")
    ap.add_argument("--stall", type=int, default=600, help="fail a wait only after this many seconds without progress")
    ap.add_argument("--hard-limit", type=int, default=6 * 3600, help="last-resort cap on one wait, seconds")
    a = ap.parse_args()
    base = f"http://127.0.0.1:{a.port}"
    lib = os.path.join(BENCH_ROOT, f"lib-{a.size}")
    guard(a.container, base, lib, mounts_of(a.container))
    man = json.load(open(os.path.join(lib, "manifest.json")))
    want = man["pictures"] + man["videos"]
    budgets = json.load(open(a.budgets)) if os.path.exists(a.budgets) else {}
    pw = "bench-" + os.urandom(6).hex()  # throwaway, test server only
    own, me, other = setup_accounts(base, pw)
    rows = []

    def save():  # after every measure, so a later failure still keeps the earlier numbers
        json.dump({"size": a.size, "box": a.box, "commit": a.commit, "date": time.strftime("%Y-%m-%d", time.gmtime()),
                   "manifest": man, "rows": rows}, open(a.out, "w"), indent=1)

    def J(name, samples, items):
        rows.append(judge(a.size, a.box, name, samples, items, budgets))
        r = rows[-1]
        log(f"row {name}: median {r['median']:,.0f} items {items} {r['result']}")
        save()

    log(f"bench {a.size} on {a.container}: {want} pictures and videos, commit {a.commit}")

    # B1: the Drive's whole-tree index (synced_index -> walk). First call after the server start = cold.
    s, js, cold, _, _ = me.call("GET", "/api/files")
    folders = len((js or {}).get("folders", [])) if s == 200 else 0
    J("B1 drive index cold ms", [cold], folders)
    # B25: photo index from empty (Photos turned on for the whole library).
    ms, n = wait_indexed(me, a.container, want, a.stall, a.hard_limit)
    J("B25 photo index from empty ms", [ms], n if n == want else 0)
    idle, _ = rss_mb(a.container)
    # B1 warm + B5: Drive list (the account root, then one month folder).
    warm = [me.call("GET", "/api/files")[2] for _ in range(a.runs)]
    J("B1/B5 drive list root ms", warm, folders)
    # The month folder is an ordinary folder of the account, not an extra (mounted) folder: the
    # server answers `?folder=` only for extra folders (404 here, which counted 0 items before
    # card 202). The Drive opens an ordinary folder from the whole-tree list, so B5 times that
    # list and counts the month folder's files in it.
    month = f"{BENCH_USER}/{LIBRARY_FOLDER}/2020/05"
    got = [me.call("GET", "/api/files", gz=True) for _ in range(a.runs)]
    J("B5 drive list month ms", [g[2] for g in got], month_files(got[-1][1], month))
    J("B1 drive list raw bytes", [got[-1][3]], folders)
    J("B1 drive list wire bytes", [got[-1][4]], folders)
    # B12 (and B10 total until the per-step server log lines land): first Photos page, all=1.
    got = [me.call("GET", "/api/photos?all=1", gz=True) for _ in range(a.runs)]
    n_all = len((got[-1][1] or {}).get("photos", []))
    J("B12 photos all=1 ms", [g[2] for g in got], n_all if n_all == want else 0)
    J("B12 photos all=1 raw bytes", [got[-1][3]], n_all)
    J("B12 photos all=1 wire bytes", [got[-1][4]], n_all)
    # Card 188. B12c = the first list after the server start (the kept list is built); B12p = the poll
    # `since=<gen>` of the last list, nothing changed (what an open Photos tab sends every few seconds).
    J("B12c photos all=1 first list ms", [got[0][2]], n_all)
    gen = (got[-1][1] or {}).get("gen")
    if gen is not None:
        pg = [me.call("GET", f"/api/photos?all=1&since={gen}", gz=True) for _ in range(a.runs)]
        J("B12p photos all=1 poll ms", [g[2] for g in pg], 1 if pg[-1][0] == 200 and (pg[-1][1] or {}).get("full") is False else 0)
        J("B12p photos all=1 poll wire bytes", [pg[-1][4]], 1)
    # Compression choice (card 202): the same list as br, gzip and uncompressed, with server CPU per request.
    for enc in ("br", "gzip", "identity"):
        c0 = cpu_ms(a.container)
        got = [me.call("GET", "/api/photos?all=1", gz=enc) for _ in range(a.runs)]
        cpu = (cpu_ms(a.container) - c0) / a.runs
        J(f"B12 all=1 {enc} ms", [g[2] for g in got], n_all)
        J(f"B12 all=1 {enc} wire bytes", [got[-1][4]], n_all)
        J(f"B12 all=1 {enc} server cpu ms", [cpu], n_all)
    # Card 187. B30: 40 thumbnails already made (second pass), each timed alone.
    ids = [p["id"] for p in (got[-1][1] or {}).get("photos", [])[:40] if p.get("id")]
    for i in ids:  # first pass makes them
        me.raw("GET", f"/api/photos/thumb/{i}/256", None)
    thumbs = [me.raw("GET", f"/api/photos/thumb/{i}/256", None) for i in ids]
    ok_thumbs = [t[2] for t in thumbs if t[0] == 200]
    J("B30 thumbnail made p50 ms", ok_thumbs, len(ok_thumbs))
    J("B30 thumbnail made p95 ms", [p95(ok_thumbs)] if ok_thumbs else [], len(ok_thumbs))
    # B31: a Doc save while 40 thumbnails load (all at once, from other threads).
    s0, made, _ = me.raw("POST", f"/api/files?folder={BENCH_USER}&name=bench-save.txt&as_is=1", b"v0")
    fid = (made or {}).get("id", "")
    saves = []
    for k in range(a.runs):
        th = [threading.Thread(target=me.raw, args=("GET", f"/api/photos/thumb/{i}/1024", None)) for i in ids]
        for t in th:
            t.start()
        st, _, ms = me.raw("PUT", f"/api/files/{fid}", f"v{k + 1}".encode(), {"If-Match": "*"})
        for t in th:
            t.join()
        if st == 200:
            saves.append(ms)
    J("B31 doc save while 40 thumbnails load ms", saves, len(saves) if s0 in (200, 201) else 0)
    # B32: Drive list with the short list cache bypassed (a query it has never seen).
    fresh = [me.call("GET", f"/api/files?nocache={os.urandom(4).hex()}")[2] for _ in range(a.runs)]
    J("B32 drive list uncached ms", fresh, folders)
    # B33: server memory with the id maps loaded.
    J("B33 server RSS id maps loaded MB", [rss_mb(a.container)[0]], folders)
    # Privacy: the other account sees none of the bench pictures (a correct 0, not a 0-item compare).
    leak = len((other.call("GET", "/api/photos?all=1")[1] or {}).get("photos", []))
    if leak:
        rows.append({"size": a.size, "measure": "other account sees bench pictures", "median": leak, "p95": leak,
                     "items": leak, "baseline": 0, "delta": None, "result": "FAIL (privacy)"})
    # B22: full rescan ("Scan now"), 3 runs: it is slow.
    scans = [wait_scan(me, a.container, a.stall, a.hard_limit) for _ in range(min(3, a.runs))]
    J("B22 full rescan ms", scans, n_all)
    now, peak = rss_mb(a.container)
    J("B7 server RSS after index MB", [idle], n_all)
    J("B7 server RSS peak MB", [peak], n_all)

    # B34 (card 187 measure stage): a picture copied in from outside Starbase (straight onto the share, as over
    # SMB) until Photos lists it; the copy is removed afterwards. A timeout is recorded as 0 items = FAIL.
    src = next(os.path.join(dp, f) for dp, _, fs in os.walk(lib) for f in sorted(fs) if f.lower().endswith(".jpg"))
    dst = os.path.join(os.path.dirname(src), "zz-copied-outside-" + os.urandom(3).hex() + ".jpg")
    with open(src, "rb") as f, open(dst, "wb") as g:
        g.write(f.read() + os.urandom(16))
    t0 = time.perf_counter()
    seen = 0
    while time.perf_counter() - t0 < 600:
        got = len(((me.call("GET", "/api/photos?all=1")[1]) or {}).get("photos", []))
        if got > n_all:
            seen = 1
            break
        time.sleep(2)
    ms = (time.perf_counter() - t0) * 1000
    os.remove(dst)
    J("B34 outside-copied picture listed in Photos ms", [ms], seen)

    print(table(rows))
    day = time.strftime("%Y-%m-%d", time.gmtime())
    save()
    if a.accept:
        json.dump(accept(rows, a.box, budgets, a.commit, day), open(a.budgets, "w"), indent=1, sort_keys=True)
        print(f"baseline stored in {a.budgets}")
    sys.exit(1 if any(r["result"].startswith("FAIL") for r in rows) else 0)


if __name__ == "__main__":
    main()
