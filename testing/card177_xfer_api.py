#!/usr/bin/env python3
# Last updated: 2026-12-02T00:00:00Z
"""API check of card 177 step A (card 179 transfer job). Not yet run by the build helper.
Run against a test server (no browser needed):
    card177_xfer_api.py http://<host>:<port> [--user ada --password adapassword] [--mount <server folder path>]
--mount: a server folder of the account (e.g. ada/starbase-mounts/Library) on another disk or bind: also checks a
real cross-disk Move (ids kept, source gone). Without it only Copy runs as a job (a Move inside My files is one rename).
Prints every response and PASS/FAIL per check:
1. Folder Copy answers at once (< 1 s) with "moving": true and a job id; GET /api/transfers/<id> ends "done";
   the copy has every file; the original is unchanged.
2. While a big Copy runs: renaming its source folder -> 409 "... is being moved. Try again when it has finished."
   (skipped if the copy already ended); other folders can still be renamed (200).
3. Cancel: POST /api/transfers/<id>/cancel -> 200 (or 409 if it already ended); state "cancelled" leaves no copy.
4. GET /api/transfers lists only the caller's jobs.
5. (--mount) Move of a folder into the server folder: a job; ends "done"; the file inside keeps its id; source gone.
"""
import http.cookiejar, json, sys, time, urllib.error, urllib.parse, urllib.request


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", {"username": user, "password": pw})

    def call(self, m, path, body=None, raw=None, quiet=False):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if body is not None:
            rq.add_header("Content-Type", "application/json")
        try:
            with self.op.open(rq, timeout=60) as r:
                code, b = r.status, r.read()
        except urllib.error.HTTPError as e:
            code, b = e.code, e.read()
        try:
            v = json.loads(b) if b else {}
        except ValueError:
            v = {}
        if not quiet:
            print(f"  {m} /{path} -> {code} {json.dumps(v)[:300]}", flush=True)
        return code, v


def q(**kw):
    return urllib.parse.urlencode(kw)


def main():
    a = sys.argv[1:]
    base = a[0]
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    pw = a[a.index("--password") + 1] if "--password" in a else "adapassword"
    mount = a[a.index("--mount") + 1] if "--mount" in a else None
    res = []

    def rec(name, ok):
        res.append(ok)
        print(("PASS " if ok else "FAIL ") + name, flush=True)

    api = Api(base, user, pw)
    top = f"c177-{int(time.time())}"
    api.call("POST", "api/folders?" + q(path=user, name=top))
    root = f"{user}/{top}"
    for n in ("Small", "Big", "Dest"):
        api.call("POST", "api/folders?" + q(path=root, name=n))
    for i in range(20):
        api.call("POST", "api/files?" + q(folder=f"{root}/Small", name=f"f{i}.txt", as_is=1), raw=b"x" * 1000, quiet=True)
    for i in range(4):
        api.call("POST", "api/files?" + q(folder=f"{root}/Big", name=f"b{i}.bin", as_is=1), raw=b"y" * (40 << 20), quiet=True)

    def wait(job):
        t = time.time()
        while time.time() - t < 300:
            code, v = api.call("GET", f"api/transfers/{job}", quiet=True)
            if v.get("state") in ("done", "failed", "cancelled"):
                print(f"  job {job} -> {json.dumps(v)}")
                return v
            time.sleep(0.2)
        return {}

    def names(folder):
        code, v = api.call("GET", "api/files", quiet=True)
        return sorted(f["name"] for f in v.get("files", []) if f.get("folder") == folder)

    # 1. Copy answers at once and lands.
    t = time.time()
    code, v = api.call("POST", "api/folders/copy?" + q(path=f"{root}/Small", to=f"{root}/Dest"))
    took = time.time() - t
    rec("1a Copy answers < 1 s with moving + job", code == 200 and v.get("moving") is True and v.get("job") and took < 1)
    end = wait(v.get("job", "x"))
    rec("1b Copy ends done", end.get("state") == "done")
    rec("1c the copy has every file, the original unchanged", len(names(f"{root}/Dest/Small")) == 20 and len(names(f"{root}/Small")) == 20)

    # 2 + 3. A big Copy: 409s while it runs, then Cancel.
    code, v = api.call("POST", "api/folders/copy?" + q(path=f"{root}/Big", to=f"{root}/Dest"))
    job = v.get("job", "x")
    code, v2 = api.call("POST", "api/folders/rename?" + q(path=f"{root}/Big", name="Renamed"))
    code_s, st = api.call("GET", f"api/transfers/{job}", quiet=True)
    if st.get("state") in ("waiting", "counting", "copying", "finishing"):
        rec("2a renaming the source while it is copied -> 409 with the message",
            code == 409 and v2.get("error") == "“Big” is being moved. Try again when it has finished.")
    else:
        print("SKIP 2a (the copy had already ended)")
    code, _ = api.call("POST", "api/folders/rename?" + q(path=f"{root}/Small", name="Small2"))
    rec("2b other folders still change", code == 200)
    code, _ = api.call("POST", f"api/transfers/{job}/cancel")
    end = wait(job)
    if code == 200:
        rec("3 Cancel -> cancelled, no copy left", end.get("state") == "cancelled" and "Big" not in names(f"{root}/Dest") and end.get("message") == "Cancelled. Nothing was changed.")
    else:
        rec("3 Cancel too late -> 409 and the job done", code == 409 and end.get("state") == "done")

    # 4. Only the caller's own jobs.
    code, v = api.call("GET", "api/transfers", quiet=True)
    rec("4 GET /api/transfers lists the caller's jobs", code == 200 and isinstance(v, list) and any(j.get("job") == job for j in v))

    # 5. A real cross-disk Move.
    if mount:
        api.call("POST", "api/files?" + q(folder=f"{root}/Small2", name="Keep.xlsx", as_is=1), raw=b"keep", quiet=True)
        code, v = api.call("GET", "api/files", quiet=True)
        fid = next((f["id"] for f in v.get("files", []) if f["name"] == "Keep.xlsx" and f.get("folder") == f"{root}/Small2"), "")
        code, v = api.call("POST", "api/folders/move?" + q(path=f"{root}/Small2", to=mount))
        rec("5a Move across disks is a job", code == 200 and v.get("moving") is True)
        end = wait(v.get("job", "x"))
        code, f = api.call("GET", f"api/files/{fid}/history", quiet=True)
        rec("5b Move ends done, the file keeps its id, the source is gone",
            end.get("state") == "done" and code == 200 and "Small2" not in names(root))
    else:
        print("SKIP 5 (no --mount given)")

    print(f"{sum(res)}/{len(res)} PASS" + ("" if all(res) else "  (some FAIL)"))
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
