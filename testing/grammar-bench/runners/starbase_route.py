#!/usr/bin/env python3
"""Runs the grammar bench THROUGH Starbase's /api/grammar (card 77): the server's LanguageTool pass
exactly as the apps will get it (signed in, rules and dialect as the server sets them).
Usage: python3 starbase_route.py SERVER-URL USERNAME PASSWORD bench.jsonl out.jsonl [en-GB|en-US]
SERVER-URL e.g. http://localhost:8080/ (the server needs STARBASE_LANGUAGETOOL_URL set).
Writes out.jsonl for score.py (character offsets; the route answers in bytes) and prints timings.
Sends 8 sentences per request, like the apps' batches; waits and retries when rate-limited (429).
Standard library only."""
import http.cookiejar, json, sys, time, urllib.error, urllib.request

base, user, password, bench, out = sys.argv[1:6]
dialect = sys.argv[6] if len(sys.argv) > 6 else "en-GB"
base = base.rstrip("/") + "/"
opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))


def call(path, body):
    req = urllib.request.Request(base + path, json.dumps(body).encode(), {"Content-Type": "application/json"})
    with opener.open(req, timeout=60) as r:
        return json.load(r)


call("api/login", {"username": user, "password": password})
with opener.open(base + "api/grammar", timeout=30) as r:
    if not json.load(r).get("on"):
        sys.exit("grammar is off on this server (STARBASE_LANGUAGETOOL_URL not set)")
rows = [json.loads(line) for line in open(bench, encoding="utf-8")]
res, times, waits = {}, [], 0
for n in range(0, len(rows), 8):
    part = rows[n:n + 8]
    while True:
        t = time.perf_counter()
        try:
            v = call("api/grammar", {"id": n, "dialect": dialect, "texts": [r["text"] for r in part]})
            break
        except urllib.error.HTTPError as e:
            if e.code != 429:
                raise
            waits += 1
            time.sleep(2)
    times.append((time.perf_counter() - t) * 1000)
    for r, found in zip(part, v["results"]):
        b = r["text"].encode("utf-8")
        ch = lambda i: len(b[:i].decode("utf-8"))
        res[r["id"]] = [{"start": ch(f["start"]), "end": ch(f["end"]), "rule": f["rule"]} for f in found]
with open(out, "w", encoding="utf-8") as f:
    for r in rows:
        f.write(json.dumps({"id": r["id"], "findings": res[r["id"]]}) + "\n")
print(f"TIMING requests={len(times)} first_ms={times[0]:.1f} mean_batch8_ms={sum(times[1:]) / max(1, len(times) - 1):.1f} rate_limited_waits={waits}")
