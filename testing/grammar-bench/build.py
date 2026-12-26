#!/usr/bin/env python3
"""Turn sentences.tsv into bench.jsonl (one line per sentence, with the mistake's character span).
Usage: python3 build.py   (run from this folder). Fails loudly if a 'wrong' text is missing or not unique."""
import json, sys, collections
out, bad, n = [], [], collections.Counter()
for line in open("sentences.tsv", encoding="utf-8"):
    if line.startswith("#") or not line.strip():
        continue
    typ, text, wrong, fix = line.rstrip("\n").split("\t")
    n[typ] += 1
    item = {"id": f"{typ}-{n[typ]:02d}", "type": typ, "text": text}
    if typ != "correct":
        if text.count(wrong) != 1:
            bad.append(f"{item['id']}: '{wrong}' occurs {text.count(wrong)} times in: {text}")
            continue
        s = text.index(wrong)
        item.update(start=s, end=s + len(wrong), wrong=wrong, fix=None if fix == "-" else fix)
    out.append(item)
if bad:
    sys.exit("\n".join(bad))
with open("bench.jsonl", "w", encoding="utf-8") as f:
    for it in out:
        f.write(json.dumps(it, ensure_ascii=False) + "\n")
err = sum(v for k, v in n.items() if k != "correct")
print(f"{len(out)} sentences: {err} with a mistake in {len(n)-1} types, {n['correct']} correct")
for k, v in sorted(n.items()):
    print(f"  {k:16} {v}")
