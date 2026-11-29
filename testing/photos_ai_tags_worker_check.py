#!/usr/bin/env python3
"""Photos AI tags, worker step (card 31): a whole run against a throwaway test server.

Runs ON the box that hosts the test server's Docker container, because this step has no API or
screen yet: AI tags are switched in the photo index (SQLite) with the container stopped.

  python3 -I photos_ai_tags_worker_check.py --url http://localhost:PORT --name CONTAINER \
      --cache PHOTO_CACHE_DIR --old-app DIR_WITH_A_SERVER_BUILT_FROM_MAIN --pics DIR_WITH_JPGS

What it proves (PASS/FAIL lines):
  1. an index made by the old server (--old-app, built from main) steps up and keeps its pictures;
     People's "missing model files" list names face models only;
  2. AI tags on: the server downloads the picture model itself and the file's SHA-256 is the pinned one;
  3. real pictures get tags (printed, for a person to judge), with the default (standard) model;
  4. AI tags off: new pictures are not tagged; on again: they are, the earlier ones are not redone;
  5. another account is refused this folder (403), and its own Photos lists have none of these
     pictures or their tags.
"""
import argparse
import glob
import hashlib
import http.cookiejar
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

STANDARD_SHA = "01612793077b95594092cd0ce99d260ddb0c36158c91bc76cdb971852e12752c"
RES = []


def rec(name, ok, detail=""):
    RES.append(bool(ok))
    print(("PASS " if ok else "FAIL ") + name, detail, flush=True)


def sh(*cmd, check=True):
    return subprocess.run(cmd, check=check, capture_output=True, text=True).stdout.strip()


class Client:
    def __init__(self, base, user, password):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", {"username": user, "password": password})

    def call(self, method, path, body=None):
        data = body if isinstance(body, bytes) else (json.dumps(body).encode() if body is not None else None)
        req = urllib.request.Request(self.base + path, data=data, method=method)
        if data is not None:
            req.add_header("Content-Type", "application/octet-stream" if isinstance(body, bytes) else "application/json")
        with self.op.open(req, timeout=120) as r:
            raw = r.read()
        try:
            return json.loads(raw) if raw else {}
        except ValueError:
            return {}


def q(**kw):
    return urllib.parse.urlencode(kw)


def names(x):
    """Every "name" in a listing, whatever its shape, with its state."""
    out = {}
    if isinstance(x, dict):
        if isinstance(x.get("name"), str) and "state" in x:
            out[x["name"]] = x["state"]
        for v in x.values():
            out.update(names(v))
    elif isinstance(x, list):
        for v in x:
            out.update(names(v))
    return out


def wait_up(url, secs=90):
    end = time.time() + secs
    while time.time() < end:
        try:
            urllib.request.urlopen(url, timeout=3).read()
            return True
        except Exception:
            time.sleep(1)
    return False


def upload(c, folder, files, secs=300):
    for f in files:
        c.call("POST", "api/files?" + q(folder=folder, name=os.path.basename(f), as_is=1), open(f, "rb").read())
    c.call("POST", "api/photos/enable?" + q(folder=folder))
    want = {os.path.basename(f) for f in files}
    end = time.time() + secs
    while time.time() < end:
        st = names(c.call("GET", "api/photos?" + q(folder=folder, sub=1)))
        if all(st.get(n) in ("ready", "unsupported", "failed") for n in want):
            return st
        time.sleep(2)
    sys.exit(f"FAIL pictures not indexed in {secs}s: {st}")


def db(cache, sql, args=(), write=False):
    """Reads go to a copy (the running server holds the index); writes need the container stopped."""
    src = os.path.join(cache, "index.sqlite")
    if write:
        c = sqlite3.connect(src, timeout=20)
        c.execute(sql, args)
        c.commit()
        c.close()
        return []
    with tempfile.TemporaryDirectory() as d:
        for ext in ("", "-wal"):
            if os.path.exists(src + ext):
                shutil.copy(src + ext, os.path.join(d, "index.sqlite" + ext))
        c = sqlite3.connect(os.path.join(d, "index.sqlite"))
        try:
            return c.execute(sql, args).fetchall()
        except sqlite3.OperationalError as e:
            return [("error", str(e))]
        finally:
            c.close()


def switch(a, on):
    sh("docker", "stop", a.name)
    db(a.cache, "INSERT INTO settings(k, v) VALUES('ai_tags', ?1) ON CONFLICT(k) DO UPDATE SET v = excluded.v", ("on" if on else "off",), write=True)
    sh("docker", "start", a.name)
    if not wait_up(a.url):
        sys.exit("FAIL server did not come back")


def done(a):
    r = db(a.cache, "SELECT count(*) FROM ai_tags_done")
    return r[0][0] if r and r[0][0] != "error" else -1


def mem(a):
    return sh("docker", "stats", "--no-stream", "--format", "{{.MemUsage}}", a.name, check=False)


def main():
    ap = argparse.ArgumentParser()
    for k in ("url", "name", "cache", "old-app", "pics"):
        ap.add_argument("--" + k, required=True)
    a = ap.parse_args()
    a.old_app = getattr(a, "old_app")
    pics = sorted(glob.glob(a.pics + "/*.jpg"))
    half = len(pics) // 2
    first, second = pics[:half], pics[half:]

    # 1. An index made by the old server.
    run = json.loads(sh("docker", "inspect", a.name))[0]
    sh("docker", "stop", a.name)
    shutil.rmtree(a.cache, ignore_errors=True)
    os.makedirs(a.cache)
    old = a.name + "old"
    sh("docker", "rm", "-f", old, check=False)
    binds = [b for b in run["HostConfig"]["Binds"] if not b.split(":")[1] == "/app"]
    port = urllib.parse.urlparse(a.url).port
    cmd = ["docker", "run", "-d", "--name", old, "-p", f"{port}:8080", "--memory", "1536m", "--memory-swap", "1536m", "-v", a.old_app + ":/app:ro"]
    for b in binds:
        cmd += ["-v", b]
    for e in run["Config"]["Env"]:
        if not e.startswith("PATH="):
            cmd += ["-e", e]
    sh(*cmd, run["Config"]["Image"], "/app/starsheets-server")
    if not wait_up(a.url):
        sys.exit("FAIL old server did not start")
    ada = Client(a.url, "ada", "adapassword")
    folder = ada.call("POST", "api/folders?" + q(name=f"AI tags {int(time.time())}")).get("path")
    before = upload(ada, folder, first)
    sh("docker", "rm", "-f", old)
    v_old = db(a.cache, "PRAGMA user_version")[0][0]
    n_old = db(a.cache, "SELECT count(*) FROM photos")[0][0]
    sh("docker", "start", a.name)
    if not wait_up(a.url):
        sys.exit("FAIL new server did not start on the old index")
    ada = Client(a.url, "ada", "adapassword")
    time.sleep(5)
    after = names(ada.call("GET", "api/photos?" + q(folder=folder, sub=1)))
    v_new = db(a.cache, "PRAGMA user_version")[0][0]
    n_new = db(a.cache, "SELECT count(*) FROM photos")[0][0]
    rec("old index steps up and keeps its pictures", v_old < v_new == 8 and n_old == n_new >= len(first) and before == after, f"version {v_old}->{v_new}, pictures {n_old}->{n_new}, list same={before == after}")
    people = ada.call("GET", "api/photos/people")
    miss = [m.get("file") for m in people.get("missing", [])]
    rec("People's missing list has face models only", not any("siglip" in (f or "") for f in miss), f"missing={miss}")
    rec("tags are off until switched on", done(a) == 0 and not os.path.exists(os.path.join(a.cache, "models", "siglip2_base_patch16_256_vision.onnx")), f"done={done(a)}")

    # 2 + 3. On: the model is downloaded, checked, and the pictures are tagged.
    switch(a, True)
    t0 = time.time()
    peak = ""
    while time.time() - t0 < 1500 and done(a) < len(first):
        peak = max(peak, mem(a), key=lambda s: float(s.split("MiB")[0]) if "MiB" in s.split("/")[0] else 0)
        time.sleep(10)
    log = sh("docker", "logs", a.name, check=False) + subprocess.run(["docker", "logs", a.name], capture_output=True, text=True).stderr
    print("log:", [ln for ln in log.splitlines() if ln.startswith("tags:")], flush=True)
    model = glob.glob(os.path.join(a.cache, "models", "siglip2_*.onnx"))
    sha = hashlib.sha256(open(model[0], "rb").read()).hexdigest() if len(model) == 1 else ""
    rec("the server downloaded the standard model, checksum as pinned", sha == STANDARD_SHA, f"{[os.path.basename(m) for m in model]} {sha[:12]} size={os.path.getsize(model[0]) if model else 0}")
    rec("first pictures tagged", done(a) == len(first), f"done={done(a)}/{len(first)} in {time.time() - t0:.0f}s (with the download), container memory peak seen {peak}")
    used = db(a.cache, "SELECT DISTINCT model FROM ai_tags_done")
    rec("the default model is the standard one", used == [("siglip2-standard",)] and not db(a.cache, "SELECT v FROM settings WHERE k='ai_tags_model'"), f"{used}")
    fp = db(a.cache, "SELECT count(*), min(length(emb)), max(length(emb)) FROM ai_fingerprints")
    rec("a 768-number fingerprint per picture", fp == [(len(first), 3072, 3072)], f"{fp}")
    rows1 = db(a.cache, "SELECT rowid, thumb, word, score FROM ai_tags ORDER BY rowid")

    # 4. Off: nothing new is tagged. On again: the new ones are, the old ones are left alone.
    switch(a, False)
    ada = Client(a.url, "ada", "adapassword")
    upload(ada, folder, second)
    time.sleep(75)
    rec("off: new pictures are not tagged", done(a) == len(first), f"done={done(a)} after {len(second)} more pictures and 75 s")
    switch(a, True)
    t0 = time.time()
    while time.time() - t0 < 600 and done(a) < len(pics):
        time.sleep(5)
    rows2 = db(a.cache, "SELECT rowid, thumb, word, score FROM ai_tags ORDER BY rowid")
    rec("on again: the rest is tagged, earlier pictures are not redone", done(a) == len(pics) and rows2[: len(rows1)] == rows1, f"done={done(a)}/{len(pics)} in {time.time() - t0:.0f}s")

    print("TAGS (for a person to judge):")
    for name, tags in db(a.cache, "SELECT p.name, group_concat(t.word || ' ' || round(t.score, 3), ', ') FROM photos p LEFT JOIN (SELECT * FROM ai_tags ORDER BY score DESC) t ON t.thumb = COALESCE(p.thumb, p.hash) GROUP BY p.name ORDER BY p.name"):
        print(f"  {name}: {tags}")

    # 5. Another account.
    bob = Client(a.url, "bob", "bobspassword")

    def bob_get(path):
        """What bob is given: the reply, or "HTTP 403" when the server refuses (which is the right answer)."""
        try:
            return bob.call("GET", path)
        except urllib.error.HTTPError as e:
            return f"HTTP {e.code}"

    theirs = bob_get("api/photos?" + q(folder=folder, sub=1))
    rec("bob is refused ada's photo folder", theirs == "HTTP 403", f"got {str(theirs)[:60]}")
    mine = bob.call("POST", "api/folders?" + q(name=f"Bob {int(time.time())}")).get("path")
    bob.call("POST", "api/photos/enable?" + q(folder=mine))
    asked = ["api/photos?" + q(sub=1), "api/photos?" + q(folder=mine, sub=1), "api/photos/people", "api/photos/places?all=1", "api/photos/albums", "api/photos/status"]
    got = {p: bob_get(p) for p in asked}
    seen = json.dumps(got)
    words = {w for (w,) in db(a.cache, "SELECT DISTINCT word FROM ai_tags")}
    leak = [os.path.basename(p) for p in pics if os.path.basename(p) in seen] + [w for w in words if json.dumps(w) in seen]
    codes = {p.split("?")[0] + ("?folder=mine" if "folder=" in p else ""): (v if isinstance(v, str) else "200") for p, v in got.items()}
    rec("bob's own Photos lists show none of ada's pictures or tags", not leak and "ai_tags" not in seen and not isinstance(got[asked[1]], str), f"leak={leak} replies={codes}")

    print("RESULT", "PASS" if all(RES) else "FAIL", f"{sum(RES)}/{len(RES)}")
    sys.exit(0 if all(RES) else 1)


if __name__ == "__main__":
    main()
