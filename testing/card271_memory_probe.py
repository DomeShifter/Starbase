#!/usr/bin/env python3
"""Card 271: server memory after several big Bin jobs in a row.

Seeds N files (default 6000) once in a new folder of ada's, then ROUNDS times (default 5):
Bin all of them as one job, wait for it, Undo it (one restore job), wait, settle, and print the
server's RSS. Memory should come back near the idle level after each round (before card 271 it
climbed job after job).

    python3 testing/card271_memory_probe.py <server url> [--n 6000] [--rounds 5]
        [--rss-cmd "<shell command that prints the server's RSS in kB>"]

--rss-cmd (or env RSS_CMD) is a shell command printing the server process's RSS in kB, e.g. a
`grep VmRSS /proc/<pid>/status` run wherever the server is. Server only: no browser, no UI.
"""
import argparse
import http.cookiejar
import json
import os
import subprocess
import time
import urllib.parse
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor


def q(s):
    return urllib.parse.quote(s, safe="")


class User:
    def __init__(self, base, who="ada"):
        self.base = base
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", json.dumps({"username": who, "password": who + "password"}).encode())

    def call(self, method, path, data=None, ct="application/json"):
        rq = urllib.request.Request(self.base + path, data=data, method=method)
        if data is not None:
            rq.add_header("Content-Type", ct)
        with self.op.open(rq, timeout=300) as r:
            b = r.read()
        return json.loads(b) if b else {}

    def run_job(self, body):
        job = self.call("POST", "api/files/batch?refused=%7B%7D", json.dumps(body).encode())["job"]
        while True:
            st = self.call("GET", f"api/files/batch/{job}")
            if st.get("state") != "running":
                return st
            time.sleep(0.5)


def sample_latency(me, secs):
    """A small request every 0.2 s for `secs` (the job threads slim and give memory back in this
    time): returns each one's time in ms. A 404 answer is fine: it went through the server."""
    out, end = [], time.time() + secs
    while time.time() < end:
        t = time.time()
        try:
            me.call("GET", "api/files/batch/none271")
        except urllib.error.HTTPError:
            pass
        out.append((time.time() - t) * 1000)
        time.sleep(0.2)
    return out


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(len(xs) * p / 100))] if xs else 0.0


def rss_mb(cmd):
    out = subprocess.run(cmd, shell=True, capture_output=True, text=True, timeout=60).stdout.split()
    return int(out[-1]) // 1024 if out and out[-1].isdigit() else -1


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("base")
    ap.add_argument("--n", type=int, default=6000)
    ap.add_argument("--rounds", type=int, default=5)
    ap.add_argument("--settle", type=float, default=5.0)
    ap.add_argument("--rss-cmd")
    a = ap.parse_args()
    base = a.base.rstrip("/") + "/"
    cmd = a.rss_cmd or os.environ.get("RSS_CMD", "echo -1")
    me = User(base)
    print(f"idle RSS {rss_mb(cmd)} MB", flush=True)
    folder = me.call("POST", f"api/folders?path=ada&name=memprobe271_{int(time.time())}")["path"]
    with ThreadPoolExecutor(12) as ex:
        list(ex.map(lambda i: me.call("POST", f"api/files?folder={q(folder)}&name=f{i:05}.txt&as_is=1", f"c271 {i}".encode(), "application/octet-stream"), range(a.n)))
    files = me.call("GET", "api/files")
    files = files if isinstance(files, list) else files.get("files", [])
    ids = [f["id"] for f in files if isinstance(f, dict) and f.get("folder") == folder]
    assert len(ids) == a.n, ("seeded ids", len(ids))
    time.sleep(a.settle)
    print(f"after seed RSS {rss_mb(cmd)} MB", flush=True)
    rows = []
    for k in range(1, a.rounds + 1):
        t0 = time.time()
        b = me.run_job({"op": "bin", "ids": ids})
        assert b["state"] == "done" and b["binned"] == a.n, ("bin", b["state"], b.get("binned"), b.get("message"))
        after_bin = rss_mb(cmd)
        items = [{"bin": r["bin"], "original": r.get("original", "")} for r in b["results"]]
        r = me.run_job({"op": "restore", "items": items})
        assert r["state"] == "done" and r["restored"] == a.n, ("restore", r["state"], r.get("restored"), r.get("message"))
        files = me.call("GET", "api/files")
        files = files if isinstance(files, list) else files.get("files", [])
        ids = [f["id"] for f in files if isinstance(f, dict) and f.get("folder") == folder]
        assert len(ids) == a.n, ("back after undo", len(ids))
        lat = sample_latency(me, a.settle)
        settled = rss_mb(cmd)
        rows.append((k, after_bin, settled, time.time() - t0))
        print(f"round {k}: after bin {after_bin} MB, after undo + {a.settle:.0f}s {settled} MB ({time.time() - t0:.0f}s); "
              f"requests while settling (slim + memory give-back): n={len(lat)} p95={pct(lat, 95):.0f} ms max={max(lat):.0f} ms", flush=True)
    print("ROUNDS " + " ".join(f"{s}" for _, _, s, _ in rows))


if __name__ == "__main__":
    main()
