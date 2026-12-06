#!/usr/bin/env python3
"""Runs a GECToR model (gotutiyan/gector port, transformers) over the grammar bench, on CPU.
Usage: python3 gector_run.py MODEL VERB_DICT bench.jsonl out.jsonl [KEEP_CONFIDENCE MIN_ERROR_PROB]
A finding is every word the model changes, deletes or inserts next to (character offsets of the
original words). Prints load time and timings like the other runners."""
import difflib, json, re, sys, time
t0 = time.perf_counter()
import torch
from gector import GECToR, load_verb_dict, predict
torch.set_num_threads(4)
_load = torch.load  # the official .th files were saved on a GPU: load them on the CPU
torch.load = lambda *a, **k: _load(*a, **{"map_location": "cpu", **k})
model_id, vdict, bench, out = sys.argv[1:5]
KC, MEP = float(sys.argv[5]) if len(sys.argv) > 5 else 0.2, float(sys.argv[6]) if len(sys.argv) > 6 else 0.5  # defaults: Grammarly's tuned values for RoBERTa (0.2/0.5); gotutiyan roberta-base-5k: 0.3/0.6
from transformers import AutoTokenizer
if model_id.endswith(".th"):
    # Grammarly's own RoBERTa weights (Apache-2.0): roberta_1_gectorv2.th + data/output_vocabulary
    # from github.com/grammarly/gector. VOCAB_DIR sits next to the verb dictionary.
    import os
    vocab = os.path.join(os.path.dirname(os.path.abspath(vdict)), "output_vocabulary")
    model = GECToR.from_official_pretrained(model_id, special_tokens_fix=1, transformer_model="roberta-base",
                                            vocab_path=vocab, max_length=80).eval()
    tok = AutoTokenizer.from_pretrained("roberta-base", add_prefix_space=True)
    tok.add_special_tokens({"additional_special_tokens": ["$START"]})
else:
    model = GECToR.from_pretrained(model_id).eval()
    tok = AutoTokenizer.from_pretrained(model_id)
enc, dec = load_verb_dict(vdict)
load = time.perf_counter() - t0
rows = [json.loads(l) for l in open(bench, encoding="utf-8")]

def words(s):
    return [(m.group(), m.start(), m.end()) for m in re.finditer(r"\w+|[^\w\s]", s)]

def correct(texts):
    srcs = [" ".join(w for w, _, _ in words(t)) for t in texts]
    return predict(model, tok, srcs, enc, dec, batch_size=8, keep_confidence=KC, min_error_prob=MEP, n_iteration=5)

def spans(text, fixed):
    a = words(text); b = fixed.split()
    fs = []
    for op, i1, i2, j1, j2 in difflib.SequenceMatcher(a=[w for w, _, _ in a], b=b, autojunk=False).get_opcodes():
        if op == "equal": continue
        if i2 > i1: s, e = a[i1][1], a[i2 - 1][2]
        else:  # insertion: mark the word before (or after, at the start)
            k = max(i1 - 1, 0); s, e = a[k][1], a[k][2]
        fs.append({"start": s, "end": e, "rule": op})
    return fs

times = []
with open(out, "w", encoding="utf-8") as f:
    for r in rows:
        t = time.perf_counter(); fixed = correct([r["text"]])[0]; times.append((time.perf_counter() - t) * 1000)
        f.write(json.dumps({"id": r["id"], "findings": spans(r["text"], fixed)}) + "\n")
paras = [" ".join(x["text"] for x in rows[i:i + 5]) for i in range(0, len(rows), 5)]
t = time.perf_counter()
for p in paras: correct([p])
para = (time.perf_counter() - t) * 1000 / len(paras)
print(f"TIMING load_s={load:.1f} cold_first_ms={times[0]:.1f} warm_sentence_ms={sum(times[1:]) / (len(times) - 1):.2f} warm_paragraph5_ms={para:.2f}")
