#!/usr/bin/env python3
"""Score one engine's findings against bench.jsonl.
Usage: python3 score.py findings.jsonl
findings.jsonl: one line per sentence: {"id": "...", "findings": [{"start": 0, "end": 4, "rule": "..."}]}
(start/end = character offsets in the sentence). A mistake counts as CAUGHT when any finding overlaps
its span. A finding on a 'correct' sentence is a FALSE ALARM. Findings on a mistake sentence that miss
the span are counted separately ('other marks'): some sentences hold a second, unlisted slip."""
import json, sys, collections
bench = {j["id"]: j for j in map(json.loads, open("bench.jsonl", encoding="utf-8"))}
got = {j["id"]: j.get("findings", []) for j in map(json.loads, open(sys.argv[1], encoding="utf-8"))}
per = collections.defaultdict(lambda: [0, 0]); fa = fa_sent = other = 0; missing = []
for i, b in bench.items():
    f = got.get(i)
    if f is None:
        missing.append(i); f = []
    if b["type"] == "correct":
        fa += len(f); fa_sent += bool(f); continue
    hit = any(x["start"] < b["end"] and x["end"] > b["start"] for x in f)
    other += sum(1 for x in f if not (x["start"] < b["end"] and x["end"] > b["start"]))
    per[b["type"]][0] += hit; per[b["type"]][1] += 1
caught = sum(c for c, _ in per.values()); total = sum(t for _, t in per.values())
ncorrect = sum(1 for b in bench.values() if b["type"] == "correct")
print(f"{'type':16} caught/total")
for k in sorted(per):
    c, t = per[k]; print(f"{k:16} {c:3}/{t:<3} {100*c/t:5.1f}%")
prec = caught / (caught + fa) if caught + fa else 0
print(f"\nRECALL   {caught}/{total} = {100*caught/total:.1f}%")
print(f"FALSE ALARMS {fa} marks on {fa_sent}/{ncorrect} correct sentences ({100*fa_sent/ncorrect:.1f}%)")
print(f"PRECISION (caught / (caught + false alarms)) = {100*prec:.1f}%")
print(f"Other marks on mistake sentences: {other}")
if missing: print(f"WARNING: {len(missing)} sentences had no line in the findings file")
