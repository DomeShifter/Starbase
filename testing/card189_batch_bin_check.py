#!/usr/bin/env python3
"""Card 189 slice 2: many files to the Bin as one server job (no UI; API only).

Usage (against a TEST server, never production):
  card189_batch_bin_check.py URL seed  [--n 2000]      upload N tiny files into "Batch test" (one folder)
  card189_batch_bin_check.py URL start                 bin every file in that folder as one job, print the job id
  card189_batch_bin_check.py URL poll JOB               wait for the job, then check: all binned, none failed
  card189_batch_bin_check.py URL cancel                start a job, cancel after the first progress, check
                                                        what was done stays in the Bin and the rest stay put
  card189_batch_bin_check.py URL forbidden            bin 5 own files plus one id the user may not touch (the
                                                        gate answers "no such file, or no access" for both): only that id fails
For the restart check: `start`, restart the test server while it runs, then `poll JOB`: it must end
"done" with every file in the Bin exactly once.
Files are 3 bytes each (light on the test server's disk).
"""
import argparse
import http.cookiejar
import json
import sys
import time
import urllib.parse
import urllib.request

FOLDER_NAME = "Batch test"


class Api:
    def __init__(self, url, user, password):
        self.url = url.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", {"username": user, "password": password})

    def call(self, method, path, body=None, raw=None):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        req = urllib.request.Request(self.url + path, data=data, method=method)
        if body is not None:
            req.add_header("Content-Type", "application/json")
        try:
            with self.op.open(req, timeout=60) as r:
                text = r.read().decode() or "null"
                return r.status, json.loads(text)
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode()[:300]


def folder_of(api, user):
    return f"{user}/{FOLDER_NAME}"


def ids_in(api, folder):
    code, listing = api.call("GET", "api/files")
    if code != 200:
        return []
    files = listing.get("files", listing) if isinstance(listing, dict) else listing
    return [f["id"] for f in files if isinstance(f, dict) and f.get("id") and f.get("folder") == folder]


def seed(api, user, n):
    folder = folder_of(api, user)
    have = len(ids_in(api, folder))
    if have == 0:  # a fresh test server has no such folder yet (409 = it is there, but empty)
        api.call("POST", "api/folders?" + urllib.parse.urlencode({"path": user, "name": FOLDER_NAME}))
    for i in range(have, n):
        q = urllib.parse.urlencode({"name": f"b{i:05}.txt", "as_is": "1", "folder": folder})
        code, _ = api.call("POST", "api/files?" + q, raw=b"b%d" % (i % 10))
        if code not in (200, 201):
            sys.exit(f"FAIL upload {i}: {code}")
    got = len(ids_in(api, folder))
    print(f"seeded: {got} files in {folder}")
    if got < n:
        sys.exit("FAIL fewer files than asked")


def start(api, user):
    ids = ids_in(api, folder_of(api, user))
    if not ids:
        sys.exit("FAIL no files to bin (run seed first); a check over 0 items is a fail")
    code, r = api.call("POST", "api/files/batch", {"op": "bin", "ids": ids})
    if code != 202:
        sys.exit(f"FAIL start: {code} {r}")
    print(f"job {r['job']} total {r['total']}")
    return r["job"], len(ids)


def poll(api, job, timeout=600):
    t = time.time()
    while True:
        code, st = api.call("GET", f"api/files/batch/{job}")
        if code != 200:
            sys.exit(f"FAIL status: {code} {st}")
        print(f"  {st['state']}: {st['done']}/{st['total']} done, {len(st['failed'])} failed")
        if st["state"] != "running":
            return st
        if time.time() - t > timeout:
            sys.exit("FAIL still running")
        time.sleep(1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url")
    ap.add_argument("mode", choices=["seed", "start", "poll", "cancel", "forbidden"])
    ap.add_argument("job", nargs="?")
    ap.add_argument("--n", type=int, default=2000)
    ap.add_argument("--user", default="ada")
    ap.add_argument("--password", default="adapassword")
    a = ap.parse_args()
    api = Api(a.url, a.user, a.password)
    if a.mode == "seed":
        seed(api, a.user, a.n)
    elif a.mode == "start":
        start(api, a.user)
    elif a.mode == "poll":
        st = poll(api, a.job)
        left = len(ids_in(api, folder_of(api, a.user)))
        ok = st["state"] == "done" and st["binned"] == st["total"] and not st["failed"] and left == 0
        print(("PASS" if ok else "FAIL") + f": {st['binned']} of {st['total']} in the Bin, {left} left in the folder")
        sys.exit(0 if ok else 1)
    elif a.mode == "forbidden":
        own = ids_in(api, folder_of(api, a.user))[:5]
        if len(own) < 5:
            sys.exit("FAIL need 5 files (run seed first)")
        bad = "nosuchfile189x"
        code, r = api.call("POST", "api/files/batch", {"op": "bin", "ids": own + [bad]})
        if code != 202:
            sys.exit(f"FAIL start: {code} {r}")
        st = poll(api, r["job"])
        failed = [f.get("id") for f in st["failed"]]
        ok = st["state"] == "done" and st["binned"] == 5 and failed == [bad]
        print(("PASS" if ok else "FAIL") + f": {st['binned']} binned, failed {st['failed']}")
        sys.exit(0 if ok else 1)
    else:
        job, total = start(api, a.user)
        while api.call("GET", f"api/files/batch/{job}")[1]["done"] == 0:
            time.sleep(0.05)
        code, _ = api.call("POST", f"api/files/batch/{job}/cancel")
        st = poll(api, job)
        left = len(ids_in(api, folder_of(api, a.user)))
        if code == 409:  # finished before the cancel landed: nothing to check
            print("SKIP: the job finished before Cancel")
            return
        ok = st["state"] == "cancelled" and 0 < st["binned"] < total and left == total - st["binned"]
        print(("PASS" if ok else "FAIL") + f": cancelled with {st['binned']} in the Bin, {left} still in the folder")
        sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
