#!/usr/bin/env python3
"""Card 364 measure: server RSS over phases on a seeded 100k Photos library (no code under test is changed).

Usage: card364-photos-memory.py BASE_URL CONTAINER [--loads N] [--idle SECONDS] [--out FILE]
Env: SSH_HOST (Proxmox host; the container runs in CT105). Phases: start, login, files, first Photos requests,
thumbs, repeated loads, idle. RSS = VmRSS/VmHWM of the server process read from /proc through ssh.
"""
import argparse, http.cookiejar, json, os, subprocess, sys, time, urllib.request

HOST = os.environ.get("SSH_HOST", "root@192.168.178.12")


def rss(ct):
    cmd = ("pct exec 105 -- bash -c 'T=$(docker inspect -f {{.State.Pid}} %s); ID=$(docker inspect -f {{.Id}} %s); "
           "S=$(ps -eo pid,ppid,comm | awk -v t=$T \"\\$2==t{print \\$1;exit}\"); echo SRV=$S; "
           "grep -E \"^(VmRSS|VmHWM|RssAnon)\" /proc/$S/status; G=/sys/fs/cgroup/system.slice/docker-$ID.scope; "
           "echo CGANON=$(awk \"/^anon /{print \\$2}\" $G/memory.stat) CGFILE=$(awk \"/^file /{print \\$2}\" $G/memory.stat) CGPEAK=$(cat $G/memory.peak); "
           "echo KIDS=$(ps -eo ppid,rss | awk -v s=$S \"\\$1==s{n++;r+=\\$2}END{print n+0, int(r/1024)}\"); "
           "echo RC=$(docker inspect -f {{.RestartCount}} %s)'") % (ct, ct, ct)
    out = subprocess.run(["ssh", HOST, cmd], capture_output=True, text=True, timeout=60).stdout
    d = {}
    for line in out.splitlines():
        if line.startswith("RC="):
            d["restarts"] = int(line[3:])
        elif line.startswith("CGANON"):
            for kv in line.split():
                k, v = kv.split("="); d[k] = int(v) // 1048576
        elif line.startswith("KIDS="):
            n, m = line[5:].split(); d["kids"] = int(n); d["kidsMB"] = int(m)
        elif ":" in line:
            k, v = line.split(":")
            d[k] = int(v.split()[0]) // 1024
    if d.get("VmRSS", 0) < 10:
        sys.exit(f"FAIL: no sane VmRSS read, got {out!r}")
    return d


class C:
    def __init__(self, base):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def get(self, path, body=None):
        req = urllib.request.Request(self.base + path, data=json.dumps(body).encode() if body else None,
                                     method="POST" if body else "GET", headers={"Content-Type": "application/json"})
        t = time.time()
        with self.op.open(req, timeout=300) as r:
            raw = r.read()
        return raw, int((time.time() - t) * 1000)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("base"); ap.add_argument("ct")
    ap.add_argument("--loads", type=int, default=3); ap.add_argument("--idle", type=int, default=600)
    ap.add_argument("--out", default=""); ap.add_argument("--stress", action="store_true", help="10 sequential then 4-parallel /api/files rounds")
    a = ap.parse_args()
    rows = []

    def mark(phase, note=""):
        r = rss(a.ct); r.update(phase=phase, t=int(time.time() - T0), note=note); rows.append(r)
        print(f"{r['t']:5d}s {phase:28s} RSS {r['VmRSS']:5d} MB  anon {r.get('RssAnon', 0):5d}  HWM {r['VmHWM']:5d}  cg anon/file/peak {r['CGANON']}/{r['CGFILE']}/{r['CGPEAK']} kids {r['kids']}/{r['kidsMB']}MB  restarts {r['restarts']}  {note}", flush=True)

    T0 = time.time()
    c = C(a.base)
    c.get("api/login", {"username": "ada", "password": "adapassword"})
    for _ in range(90):  # the start-up rescan of the library: measure after it, and say how long it took
        st = json.loads(c.get("api/photos/status")[0])
        if not st.get("scanning") and st["pictures"]["ready"] >= 1000 and st.get("last_rescan", {}).get("seconds") is not None and time.time() - st["last_rescan"]["started"] < 3000:
            break
        time.sleep(2)
    else:
        sys.exit("FAIL: the library never finished its start-up scan")
    mark("start (index ready, scan done)", f"startup rescan {st['last_rescan']['seconds']} s, {st['pictures']['ready']} pictures")
    mark("after login")
    raw, ms = c.get("api/files"); mark("after first /api/files", f"{len(raw)//1024} KB reply, {ms} ms")
    ids = []
    for load in range(a.loads):
        for url in ("api/photos/albums", "api/photos/background", "api/photos?all=1&sort=taken", "api/photos?counts=1", "api/photos/people"):
            raw, ms = c.get(url)
            if url == "api/photos?all=1&sort=taken" and not ids:
                j = json.loads(raw); items = j.get("items") or j.get("photos") or j.get("files") or []
                ids = [i.get("id") for i in items[:300] if isinstance(i, dict) and i.get("id")]
                print(f"      all=1 items {len(items)}, thumb ids {len(ids)}, keys {list(j)[:8]}")
            mark(f"load{load + 1} {url.split('?')[0][4:]}{'?' + url.split('?')[1][:6] if '?' in url else ''}", f"{len(raw)//1024} KB, {ms} ms")
        if load == 0 and not ids:
            sys.exit("FAIL: no thumb ids in the all=1 reply (0 items compared)")
        n = 0
        for i in ids[:165]:
            try:
                c.get(f"api/photos/thumb/{i}/256"); n += 1
            except Exception:
                pass
        mark(f"load{load + 1} thumbs", f"{n} thumb replies")
        c.get("api/files"); mark(f"load{load + 1} /api/files again")
    if a.stress:
        import concurrent.futures as cf
        for k in range(10):
            time.sleep(6); c.get("api/files"); mark(f"stress seq files #{k + 1}")
        for rnd in range(3):
            time.sleep(6)  # the list cache keeps a reply a few seconds: wait it out so each round is a real build
            with cf.ThreadPoolExecutor(4) as ex:
                list(ex.map(lambda _: c.get("api/files"), range(4)))
            mark(f"stress 4 parallel files round {rnd + 1}")
        for rnd in range(3):
            with cf.ThreadPoolExecutor(4) as ex:
                list(ex.map(lambda _: c.get("api/photos?all=1&sort=taken"), range(4)))
            mark(f"stress 4 parallel all=1 round {rnd + 1}")
    end = time.time() + a.idle
    while time.time() < end:
        time.sleep(min(60, max(1, end - time.time()))); mark("idle")
    if a.out:
        json.dump(rows, open(a.out, "w"), indent=1)
    print("RESTARTS", rows[-1]["restarts"], "-> VALID only if equal to the start value", rows[0]["restarts"])


main()
