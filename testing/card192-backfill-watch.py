#!/usr/bin/env python3
"""Card 192 follow-up (PR #486) VERIFY: videos already in the photo index get their length and date filled in the
background, WITHOUT anyone opening Photos. Runs on the test box next to the test server (stdlib only).

  python3 card192-backfill-watch.py BASE INDEX EXPECTED FOLDER [--once] [--max-s 1800] [--probe FOLDER]

BASE      test server URL (logs in as the test owner ada)
INDEX     the server's index.sqlite (read from a COPY each round, never the live file)
EXPECTED  tsv: file name, length in s, date (YYYY-MM-DDTHH:MM:SS) as written into the video
FOLDER    the store folder holding the videos (e.g. ada/c192v)
--once    print one state line and exit (seed check: expect read=0)
--probe   a picture folder listed every 2 s while filling (p50/p95 latency); never the video folder (listing it would
          read its videos itself and hide whether the background fill works)

Every 30 s prints: videos known, read, lengths matching (within 0.1 s), dates matching, header reads, server CPU.
Exit 1 when no video row was found, when the fill does not finish in --max-s, or when any length/date mismatches."""
import http.cookiejar, json, os, shutil, sqlite3, subprocess, sys, tempfile, threading, time, urllib.request

a = [x for x in sys.argv[1:] if not x.startswith("--")]
base, index, expected_path, folder = a[0].rstrip("/"), a[1], a[2], a[3].strip("/")
once = "--once" in sys.argv
max_s = int(sys.argv[sys.argv.index("--max-s") + 1]) if "--max-s" in sys.argv else 1800
probe = sys.argv[sys.argv.index("--probe") + 1] if "--probe" in sys.argv else None
container = os.environ.get("C192_CONTAINER", "sstest20")
want = {}
for line in open(expected_path):
    f, d, t = line.rstrip("\n").split("\t")
    want[f] = (float(d), t)

jar = http.cookiejar.CookieJar()
op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))


def call(path, body=None):
    req = urllib.request.Request(base + path, data=json.dumps(body).encode() if body is not None else None,
                                 headers={"content-type": "application/json"})
    with op.open(req, timeout=120) as r:
        return json.loads(r.read() or b"{}")


call("/api/login", {"username": "ada", "password": "adapassword"})


def state():
    tmp = tempfile.mkdtemp()
    try:
        for ext in ("", "-wal", "-shm"):
            if os.path.exists(index + ext):
                shutil.copy(index + ext, os.path.join(tmp, "i.sqlite" + ext))
        db = sqlite3.connect(os.path.join(tmp, "i.sqlite"))
        rows = db.execute("SELECT name, duration, created, video_read FROM photos WHERE folder = ?", (folder,)).fetchall()
        db.close()
    finally:
        shutil.rmtree(tmp)
    rows = [r for r in rows if r[0] in want]
    read = [r for r in rows if r[3]]
    bad_len = [r[0] for r in read if r[1] is None or abs(r[1] - want[r[0]][0]) > 0.1]
    bad_date = [r[0] for r in read if not (r[2] or "").startswith(want[r[0]][1])]
    return len(rows), len(read), bad_len, bad_date


def reads():
    try:
        return call("/api/photos/status").get("video_header_reads_since_start", "missing")
    except Exception as e:
        return f"err:{e}"


def cpu():
    try:
        return subprocess.run(["docker", "stats", "--no-stream", "--format", "{{.CPUPerc}}", container],
                              capture_output=True, text=True, timeout=20).stdout.strip()
    except Exception:
        return "?"


lat, stop = [], threading.Event()


def prober():
    while not stop.is_set():
        t = time.time()
        try:
            n = len(call(f"/api/photos?folder={urllib.request.quote(probe)}").get("photos", []))
            lat.append((time.time() - t) * 1000 if n else -1)
        except Exception:
            lat.append(-2)
        stop.wait(2)


t0 = time.time()
known, nread, bl, bd = state()
print(f"t=0s known={known}/{len(want)} read={nread} header_reads={reads()} cpu={cpu()}", flush=True)
if known == 0:
    print("FAIL: no seeded video in the index (nothing compared)"); sys.exit(1)
if once:
    sys.exit(0)
if probe:
    threading.Thread(target=prober, daemon=True).start()
cpus = []
while True:
    time.sleep(30)
    known, nread, bl, bd = state()
    c = cpu(); cpus.append(c)
    print(f"t={time.time() - t0:.0f}s known={known} read={nread} bad_len={len(bl)} bad_date={len(bd)} "
          f"header_reads={reads()} cpu={c}", flush=True)
    if nread >= len(want) or time.time() - t0 > max_s:
        break
stop.set()
ok = sorted(x for x in lat if x >= 0)
p = lambda q: f"{ok[min(len(ok) - 1, int(q * len(ok)))]:.0f}ms" if ok else "none"
print(f"probe: n={len(lat)} ok={len(ok)} empty_or_err={len(lat) - len(ok)} p50={p(0.5)} p95={p(0.95)} max={p(1.0)}")
print(f"bad_len={bl[:5]} bad_date={bd[:5]}")
if probe and not ok:
    print("FAIL: the probe folder listing never answered with pictures"); sys.exit(1)
if nread < len(want) or bl or bd:
    print(f"FAIL: read {nread}/{len(want)}, length mismatches {len(bl)}, date mismatches {len(bd)}"); sys.exit(1)
print(f"PASS: all {nread} videos filled in {time.time() - t0:.0f}s (+ first 30 s round granularity)")
