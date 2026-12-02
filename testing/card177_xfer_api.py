#!/usr/bin/env python3
# Last updated: 2026-12-02T00:00:00Z
"""Real-input API check of card 177 step A (card 179 transfer job) against a test server (no browser).
    card177_xfer_api.py <base url> --host "<cmd running bash -s where the store lives>" --data <store dir on that host>
        --container <docker name> [--user ada --password adapassword] [--big-mb 300]
The server needs two server folders of <user>: starbase-mounts/Library (a bind = another disk) and starbase-mounts/Tiny
(a 64 MB tmpfs). Big = 3000 small files + 3 large ones, written straight to disk (like Windows Explorer).
Checks: small same-disk copy instant; big Copy = job with rising progress; 409 on rename/delete/upload of the item
being moved; Cancel half way leaves nothing; 3 jobs -> at most 2 copy at once; a file changed mid-copy is copied again;
not-enough-space refusal; cross-disk Move keeps ids; Bin put-back across disks is a job; kill -9 + start mid-Move
ends finished or rolled back, never half. Exit 1 on any FAIL (missing data = FAIL).
"""
import http.cookiejar, json, shlex, subprocess, sys, time, urllib.error, urllib.parse, urllib.request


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


def host_run(shell, cmd):
    r = subprocess.run(shlex.split(shell), input=cmd, capture_output=True, text=True, timeout=600)
    if r.returncode != 0:
        print(f"  host: {cmd[:120]} -> rc {r.returncode} {r.stderr[-300:]}", flush=True)
    return r.stdout


def q(**kw):
    return urllib.parse.urlencode(kw)


def main():
    a = sys.argv[1:]
    base = a[0]
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    pw = a[a.index("--password") + 1] if "--password" in a else "adapassword"
    shell = a[a.index("--host") + 1]  # a command that runs bash reading stdin where the store lives, e.g. "ssh x docker-host-shell bash -s"
    data = a[a.index("--data") + 1]  # the store folder on that host (the container's /data)
    container = a[a.index("--container") + 1]
    big_mb = int(a[a.index("--big-mb") + 1]) if "--big-mb" in a else 300
    res = []

    def rec(name, ok):
        res.append(ok)
        print(("PASS " if ok else "FAIL ") + name, flush=True)

    def host(cmd):
        return host_run(shell, cmd)

    api = Api(base, user, pw)
    top = f"c177-{int(time.time())}"
    api.call("POST", "api/folders?" + q(path=user, name=top))
    root = f"{user}/{top}"
    for n in ("Small", "Dest"):
        api.call("POST", "api/folders?" + q(path=root, name=n))
    for i in range(20):
        api.call("POST", "api/files?" + q(folder=f"{root}/Small", name=f"f{i}.txt", as_is=1), raw=b"x" * 1000, quiet=True)
    D = f"{data}/{root}"
    # Big: thousands of small files plus some large ones, written straight onto the disk (like Windows Explorer).
    host(f"set -e; cd '{D}'; mkdir -p Big; for s in 0 1 2; do mkdir -p Big/s$s; (cd Big/s$s; for i in $(seq 0 999); do printf 'small %s %s' $s $i > f$i.txt; done); done;"
         f" for b in 0 1 2; do head -c {big_mb}M /dev/urandom > Big/b$b.bin; done; cp -r Big Mv")
    total_files = int(host(f"find '{D}/Big' -type f | wc -l"))
    print(f"  Big: {total_files} files", flush=True)
    rec("0 setup: Big has 3000+ files", total_files >= 3003)

    def wait(job, samples=None, until=None):
        t = time.time()
        while time.time() - t < 600:
            code, v = api.call("GET", f"api/transfers/{job}", quiet=True)
            if samples is not None:
                samples.append(v)
            if until and until(v):
                return v
            if v.get("state") in ("done", "failed", "cancelled"):
                print(f"  job {job} -> {json.dumps(v)}")
                return v
            time.sleep(0.1)
        print(f"  job {job} never ended")
        return {}

    def count(rel):
        return int(host(f"[ -d '{data}/{rel}' ] && find '{data}/{rel}' -type f | wc -l || echo -1"))

    def leftovers(rel):
        return host(f"find '{data}/{rel}' -name '.starbase-moving-*' -o -name '.starbase-restoring-*' | head -3").strip()

    def copy(src, to, move=False):
        return api.call("POST", f"api/folders/{'move' if move else 'copy'}?" + q(path=src, to=to))

    # 1. A small same-disk copy stays instant (no job).
    t = time.time()
    code, v = copy(f"{root}/Small", f"{root}/Dest")
    took = time.time() - t
    rec("1 small same-disk Copy is instant, no job, every file there", code == 200 and not v.get("moving") and took < 1 and count(f"{root}/Dest/Small") == 20)

    # 2. A big Copy is a job with progress; 409 on changing it; other folders still change.
    api.call("POST", "api/folders?" + q(path=root, name="D2"))
    t = time.time()
    code, v = copy(f"{root}/Big", f"{root}/D2")
    took = time.time() - t
    job = v.get("job", "x")
    rec("2a big Copy answers < 1 s as a job", code == 200 and v.get("moving") is True and bool(v.get("job")) and took < 1)
    c409, v409 = api.call("POST", "api/folders/rename?" + q(path=f"{root}/Big", name="Renamed"))
    cdel, _ = api.call("DELETE", "api/folders?" + q(path=f"{root}/Big"))
    _, st = api.call("GET", f"api/transfers/{job}", quiet=True)
    running = st.get("state") in ("waiting", "counting", "copying", "finishing")
    rec("2b rename/delete of the item being copied -> 409 (job still running)",
        running and c409 == 409 and v409.get("error") == "“Big” is being moved. Try again when it has finished." and cdel == 409)
    code, _ = api.call("POST", "api/folders/rename?" + q(path=f"{root}/Small", name="Small2"))
    rec("2c other folders still change", code == 200)
    samples = []
    end = wait(job, samples)
    prog = [s.get("done", 0) for s in samples if s.get("state") == "copying"]
    rec(f"2d progress rises while copying ({len(prog)} samples, {sorted(set(prog))[:3]}...)", len(set(prog)) >= 2 and any(0 < p < end.get("bytes", 0) for p in prog))
    rec("2e ends done, every file copied, the original unchanged, nothing hidden left",
        end.get("state") == "done" and count(f"{root}/D2/Big") == total_files and count(f"{root}/Big") == total_files and not leftovers(root))

    # 3. Cancel half way.
    api.call("POST", "api/folders?" + q(path=root, name="D3"))
    code, v = copy(f"{root}/Big", f"{root}/D3")
    job = v.get("job", "x")
    mid = wait(job, until=lambda s: s.get("state") == "copying" and 0 < s.get("done", 0) < s.get("bytes", 1) // 2 + 1)
    print(f"  cancel at {mid.get('done')}/{mid.get('bytes')}")
    code, _ = api.call("POST", f"api/transfers/{job}/cancel")
    end = wait(job)
    rec("3 Cancel half way -> cancelled, nothing half-copied, source intact",
        mid.get("state") == "copying" and code == 200 and end.get("state") == "cancelled" and end.get("message") == "Cancelled. Nothing was changed."
        and count(f"{root}/D3") == 0 and not leftovers(f"{root}/D3") and count(f"{root}/Big") == total_files)

    # 4. Start 3: at most 2 copy at once, the third waits.
    jobs = []
    for i in range(3):
        api.call("POST", "api/folders?" + q(path=root, name=f"D4{i}"))
    # The same folder can't be copied twice at once (409), so copy three different big folders.
    for i in range(3):
        host(f"cd '{D}' && cp -r Big J{i}")
    for i in range(3):
        code, v = copy(f"{root}/J{i}", f"{root}/D4{i}")
        jobs.append(v.get("job", "x"))
    most, waited, t = 0, False, time.time()
    while time.time() - t < 600:
        st = [api.call("GET", f"api/transfers/{j}", quiet=True)[1].get("state") for j in jobs]
        most = max(most, sum(s in ("counting", "copying") for s in st))  # a slot is held while counting + copying
        waited |= "waiting" in st
        if all(s in ("done", "failed", "cancelled") for s in st):
            break
        time.sleep(0.05)
    print(f"  states at end {st}")
    rec(f"4 three jobs: at most 2 copy at once (max seen {most}), one waited, all done", most <= 2 and waited and all(s == "done" for s in st))
    host(f"cd '{D}' && rm -rf J0 J1 J2 D40 D41 D42")

    # 5. A file changed during the copy is copied again.
    api.call("POST", "api/folders?" + q(path=root, name="D5"))
    code, v = copy(f"{root}/Big", f"{root}/D5")
    job = v.get("job", "x")
    mid = wait(job, until=lambda s: s.get("state") == "copying" and s.get("done", 0) > s.get("bytes", 1) // 2)
    host(f"cd '{D}/Big' && echo changed-during-copy >> s0/f0.txt && head -c 1M /dev/urandom >> b0.bin")
    end = wait(job)
    same = host(f"cd '{D}' && cmp Big/s0/f0.txt D5/Big/s0/f0.txt && cmp Big/b0.bin D5/Big/b0.bin && echo SAME").strip()
    rec("5 files changed mid-copy are copied again (copy == changed source)", mid.get("state") == "copying" and end.get("state") == "done" and same == "SAME")

    # 6. Free space refusal (Tiny = a 64 MB disk).
    tiny = f"{user}/starbase-mounts/Tiny"
    code, v = copy(f"{root}/Big", tiny)
    end = wait(v["job"]) if v.get("job") else v
    msg = end.get("message") or end.get("error") or ""
    rec(f"6 not enough space -> refused, nothing written ({msg})", "Not enough space" in msg and count(tiny) == 0 and count(f"{root}/Big") == total_files)

    # 7. A cross-disk Move keeps ids; the source goes.
    lib = f"{user}/starbase-mounts/Library"
    api.call("POST", "api/files?" + q(folder=f"{root}/Small2", name="Keep.xlsx", as_is=1), raw=b"keep", quiet=True)
    _, v = api.call("GET", "api/files", quiet=True)
    fid = next((f["id"] for f in v.get("files", []) if f["name"] == "Keep.xlsx" and f.get("folder") == f"{root}/Small2"), "")
    code, v = copy(f"{root}/Small2", lib, move=True)
    rec("7a small Move across disks is a job", code == 200 and v.get("moving") is True)
    end = wait(v.get("job", "x"))
    hc, hv = api.call("GET", f"api/files/{fid}/history")
    rec("7b Move done, Keep.xlsx keeps its id (history 200), all 21 files there, source gone",
        bool(fid) and end.get("state") == "done" and hc == 200 and count(f"{lib}/Small2") == 21 and count(f"{root}/Small2") == -1)

    # 8. Bin put-back across disks runs as a job (an old account-Bin item whose place is now on a server folder).
    api.call("POST", "api/folders?" + q(path=root, name="Leg"))
    host(f"cd '{D}/Leg' && head -c 300M /dev/urandom > big.bin && echo hi > a.txt")
    api.call("DELETE", "api/folders?" + q(path=f"{root}/Leg"))
    _, bins = api.call("GET", "api/bin?" + q(space=user), quiet=True)
    item = next((b for b in (bins if isinstance(bins, list) else []) if b.get("original") == f"{root}/Leg"), {})
    host(f"sed -i 's#\"{root}/Leg\"#\"{lib}/Leg\"#g' '{data}/.starsheets/bin.json'")
    t = time.time()
    code, v = api.call("POST", "api/bin/restore?" + q(space=user, name=item.get("name", "Leg")))
    took = time.time() - t
    _, js = api.call("GET", "api/transfers")
    pj = next((j for j in (js if isinstance(js, list) else []) if j.get("name") == "Leg" or "Leg" in str(j.get("path", ""))), {})
    rec(f"8a put-back across disks answers at once as a job ({took:.2f}s, job {pj.get('job')})", code == 200 and v.get("copying") is True and took < 1 and bool(pj))
    end = wait(pj.get("job", "x")) if pj else {}
    rec("8b put-back done: both files on the server folder, nothing hidden left", end.get("state") == "done" and count(f"{lib}/Leg") == 2 and not leftovers(lib))

    # 9. Server restart (kill -9) mid-Move: finished or rolled back, never half.
    code, v = copy(f"{root}/Mv", lib, move=True)
    job = v.get("job", "x")
    mid = wait(job, until=lambda s: s.get("state") == "copying" and s.get("done", 0) > s.get("bytes", 1) // 4)
    cup, _ = api.call("POST", "api/files?" + q(folder=f"{root}/Mv/s0", name="new.txt", as_is=1), raw=b"n")
    rec("9a saving a new file inside a folder being moved -> 409", cup == 409)
    host(f"docker kill {container} >/dev/null && docker start {container} >/dev/null")
    t = time.time()
    while time.time() - t < 120:
        try:
            api = Api(base, user, pw)
            break
        except Exception:
            time.sleep(1)
    time.sleep(3)
    src_n, dst_n = count(f"{root}/Mv"), count(f"{lib}/Mv")
    _, st = api.call("GET", f"api/transfers/{job}")
    rolled = src_n == total_files and dst_n == -1
    finished = src_n == -1 and dst_n == total_files
    rec(f"9b restart mid-Move ({mid.get('done')}/{mid.get('bytes')}): rolled back={rolled} finished={finished}, no hidden copy, job closed ({st.get('state')})",
        mid.get("state") == "copying" and (rolled or finished) and not leftovers(lib) and st.get("state") in ("done", "failed", "cancelled"))

    host(f"rm -rf '{D}' '{data}/{lib}/Mv' '{data}/{lib}/Small2' '{data}/{lib}/Leg'")

    print(f"{sum(res)}/{len(res)} PASS" + ("" if all(res) else "  (some FAIL)"))
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
