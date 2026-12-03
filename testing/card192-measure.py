#!/usr/bin/env python3
"""Card 192 MEASURE (spec-192 V1): time from a test-server restart until All photos (all=1) lists every seeded
video WITH its length. Run right after `docker restart sstestN` (pass the restart's start time):

  T0=$(date +%s.%N); <restart the container>; python3 testing/card192-measure.py BASE "$T0" [prefix] [expected]

Logs in as the test owner `ada`, polls /api/photos?all=1 (retrying while the server comes back), and prints one line:
  MEASURE ready_ms=<restart -> server answers> lengths_ms=<restart -> every video has a length> first_all_ms=<the
  first all=1 request's own time> videos=<n> with_length=<n> header_reads=<video_header_reads_since_start>
On main all=1 gives no length at all, so lengths_ms is "never" there; first_all_ms is the comparable number
(main reads every video header inside that request). Exit 1 when no video was listed (no silent pass)."""
import http.cookiejar, json, sys, time, urllib.request

base, t0 = sys.argv[1].rstrip("/"), float(sys.argv[2])
prefix = sys.argv[3] if len(sys.argv) > 3 else "c192-"
want = int(sys.argv[4]) if len(sys.argv) > 4 else 1
jar = http.cookiejar.CookieJar()
op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))


def call(path, body=None):
    req = urllib.request.Request(base + path, data=json.dumps(body).encode() if body is not None else None,
                                 headers={"content-type": "application/json"})
    with op.open(req, timeout=600) as r:
        return json.loads(r.read() or b"{}")


ready = None
while ready is None:
    try:
        call("/api/login", {"username": "ada", "password": "adapassword"})
        ready = time.time()
    except Exception:
        if time.time() - t0 > 300:
            sys.exit("FAIL server did not come back in 300 s")
        time.sleep(0.05)
first, lengths, vids, withlen = None, None, 0, 0
while time.time() - t0 < 600:
    a = time.time()
    got = [p for p in call("/api/photos?all=1").get("photos", []) if p["name"].startswith(prefix) and p["name"].endswith(".mp4")]
    if first is None:
        first = time.time() - a
    vids, withlen = len(got), sum(1 for p in got if p.get("duration"))
    if vids >= want and withlen == vids:
        lengths = time.time()
        break
    if vids >= want and first is not None and time.time() - t0 > 60:
        break  # main: lengths never appear in all=1
    time.sleep(0.2)
try:
    reads = call("/api/photos/status").get("video_header_reads_since_start", "absent")
except Exception as e:
    reads = f"error {e}"
ms = lambda t: "never" if t is None else round((t - t0) * 1000)
print(f"MEASURE ready_ms={ms(ready)} lengths_ms={ms(lengths)} first_all_ms={round(first * 1000)} videos={vids} "
      f"with_length={withlen} header_reads={reads}", flush=True)
sys.exit(0 if vids >= want else 1)
