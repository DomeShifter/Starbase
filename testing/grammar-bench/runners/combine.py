#!/usr/bin/env python3
"""Unions several engines' findings files into one (a sentence's findings = all engines' marks), so a
layered setup (e.g. Harper in the browser + LanguageTool on the server) can be scored with score.py.
Usage: python3 combine.py out.jsonl a.jsonl b.jsonl [...]"""
import json, sys
merged = {}
for path in sys.argv[2:]:
    for line in open(path, encoding="utf-8"):
        j = json.loads(line); merged.setdefault(j["id"], []).extend(j.get("findings", []))
with open(sys.argv[1], "w", encoding="utf-8") as f:
    for i, fs in merged.items():
        f.write(json.dumps({"id": i, "findings": fs}) + "\n")
