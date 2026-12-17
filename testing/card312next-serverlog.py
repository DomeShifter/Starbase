#!/usr/bin/env python3
"""Card 312 s312next: per-request server numbers from a test server's log (lock wait + total_ms, lockstat.rs lines
`req <METHOD /api/..> wait_ms=.. hold_ms=.. total_ms=N`). Reads stdin (docker logs output), prints per route: count, median/max total_ms,
median/max wait_ms. Usage: ssh HOST "pct exec 105 -- docker logs sstest38 --since 2026-12-18T01:00:00" 2>&1 | python3 testing/card312next-serverlog.py [--selftest]
0 lines parsed = FAIL (exit 1)."""
import re, statistics, sys
from collections import defaultdict
RE = re.compile(r"req (?P<label>\S+ \S+).*?\bwait_ms=(?P<w>\d+).*?\btotal_ms=(?P<t>\d+)")
def parse(lines):
    d = defaultdict(list)
    for ln in lines:
        m = RE.search(ln)
        if m: d[m["label"]].append((int(m["t"]), int(m["w"])))
    return d
def main():
    if "--selftest" in sys.argv:
        d = parse(["req GET /api/photos wait_ms=3 hold_ms=9 takes=2 total_ms=40", "req GET /api/photos wait_ms=5 hold_ms=1 takes=1 total_ms=60", "noise"])
        ok = d["GET /api/photos"] == [(40, 3), (60, 5)]
        print("SERVERLOG SELFTEST " + ("PASS" if ok else "FAIL")); sys.exit(0 if ok else 1)
    d = parse(sys.stdin)
    if not d: print("FAIL: 0 request lines parsed (log empty, or the line format changed)"); sys.exit(1)
    print(f"{'route':34} {'n':>5} {'total med':>9} {'total max':>9} {'wait med':>8} {'wait max':>8}")
    for k, v in sorted(d.items(), key=lambda kv: -max(t for t, _ in kv[1])):
        t = [a for a, _ in v]; w = [b for _, b in v]
        print(f"{k:34} {len(v):5} {statistics.median(t):9.0f} {max(t):9} {statistics.median(w):8.0f} {max(w):8}")
main()
