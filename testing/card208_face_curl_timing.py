#!/usr/bin/env python3
# Last updated: 2026-12-03T07:41:25Z
"""Card 208, server side only (no browser): how long does one face picture take while face finding is busy?

    card208_face_curl_timing.py URL [--user ada --password adapassword] [--n 50]

Signs in, reads the People list (unnamed groups included), and times --n face-picture requests
(GET api/photos/people/face/<face>/<photo>) with curl, one after the other, each a face not asked for
before in this run (picked from the end of the list, so a page that was just shown has not warmed them).
Prints every time and `median/p95 ms`. Works on main and on the PR alike (no test hook needed).
FAIL (exit 1) when fewer than --n faces exist or any request is not 200: never a silent pass."""
import argparse, os, statistics, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from card182_people_merge_api_check import Api  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument("url"); ap.add_argument("--user", default="ada"); ap.add_argument("--password", default="adapassword")
ap.add_argument("--n", type=int, default=50)
a = ap.parse_args()
api = Api(a.url, a.user, a.password)
code, v = api.call("GET", "api/photos/people?groups=100000")
if code != 200 or not isinstance(v, dict) or not v.get("groups"):
    sys.exit(f"FAIL people list {code}: no groups")
covers = [(g["cover"]["face"], g["cover"]["id"]) for g in v["groups"] if isinstance(g.get("cover"), dict)]
covers = list(dict.fromkeys(covers))[::-1][: a.n]
if len(covers) < a.n:
    sys.exit(f"FAIL only {len(covers)} faces, need {a.n}")
jar = next(h.cookiejar for h in api.op.handlers if hasattr(h, "cookiejar"))
cookie = "; ".join(f"{c.name}={c.value}" for c in jar)
if not cookie:
    sys.exit("FAIL no session cookie after login")
ms, bad = [], []
for face, pid in covers:
    out = subprocess.run(["curl", "-s", "-o", "/dev/null", "-H", f"Cookie: {cookie}", "-w", "%{http_code} %{time_total}",
                          f"{api.base}api/photos/people/face/{face}/{pid}"], capture_output=True, text=True).stdout.split()
    if len(out) != 2 or out[0] != "200":
        bad.append((face, out))
        continue
    ms.append(round(float(out[1]) * 1000))
print("times ms:", ms)
if bad:
    sys.exit(f"FAIL {len(bad)} requests not 200: {bad[:3]}")
p95 = sorted(ms)[max(0, int(round(0.95 * len(ms))) - 1)]
print(f"faces={len(ms)} median={statistics.median(ms):.0f} p95={p95} max={max(ms)} ms")
