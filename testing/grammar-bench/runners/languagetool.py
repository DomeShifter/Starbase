#!/usr/bin/env python3
"""Runs a LanguageTool server over the grammar bench.
Usage: python3 languagetool.py URL bench.jsonl out-prefix
URL is the server's /v2/check address. British English, default (not picky) level.
Writes out-prefix.all.jsonl (every match) and out-prefix.nospell.jsonl (spelling matches, category
TYPOS, left out: Starbase's own speller does spelling), and prints timings: first sentence (cold),
mean of the rest (warm), and a 5-sentence paragraph mean. Standard library only."""
import json, sys, time, urllib.parse, urllib.request

url, bench, out = sys.argv[1], sys.argv[2], sys.argv[3]
rows = [json.loads(l) for l in open(bench, encoding="utf-8")]

def check(text):
    data = urllib.parse.urlencode({"text": text, "language": "en-GB"}).encode()
    with urllib.request.urlopen(url, data, timeout=120) as r:
        return json.load(r)["matches"]

times, res = [], []
for r in rows:
    t = time.perf_counter(); m = check(r["text"]); times.append((time.perf_counter() - t) * 1000)
    res.append((r["id"], m))
paras = [" ".join(x["text"] for x in rows[i:i + 5]) for i in range(0, len(rows), 5)]
t = time.perf_counter()
for p in paras: check(p)
para = (time.perf_counter() - t) * 1000 / len(paras)
for name, keep in (("all", lambda m: True), ("nospell", lambda m: m["rule"]["category"]["id"] != "TYPOS")):
    with open(f"{out}.{name}.jsonl", "w", encoding="utf-8") as f:
        for i, ms in res:
            fs = [{"start": m["offset"], "end": m["offset"] + m["length"], "rule": m["rule"]["id"]} for m in ms if keep(m)]
            f.write(json.dumps({"id": i, "findings": fs}) + "\n")
print(f"TIMING cold_first_ms={times[0]:.1f} warm_sentence_ms={sum(times[1:]) / (len(times) - 1):.2f} warm_paragraph5_ms={para:.2f}")
