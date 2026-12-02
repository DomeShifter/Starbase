#!/usr/bin/env python3
"""Card 182, Rec 11: measure how well Photos > People groups faces.

Runs the server's own face detector, embedder and grouping (`faces_eval`, an ignored test in
starsheets/crates/server/src/photos/faces_eval.rs) on labelled picture sets and prints, per set and
variant: entries, one-face entries, wrong joins, entries per real person, and "Same person?"
questions (same-person / wrong-person). Then applies the card's ship gate.

A set is a folder of pictures named <person><number>.jpg (aldrin0.jpg, aldrin1.jpg, ...). If
testing/people_grouping_labels/<set>.txt exists, it labels EVERY face (strangers as unknown-N), so a
wrong join anywhere counts; otherwise only the biggest face of each picture is labelled, from the
file name. To label a new set, run once with FACE_EVAL_CROPS=DIR set: each face is saved as
DIR/<set>/<picture>-<k>.jpg (k = left to right) to look at. The NASA Commons seed (16 portraits of
4 people, 23 faces, fully labelled) is the standard set.

Usage:
  people_grouping_eval.py --models DIR nasa=DIR [trial=DIR ...]
      [--ssh USER@HOST --container NAME --remote-src DIR]   # run cargo on a build box
Needs `--features ml` to build (ONNX Runtime) and the face models (yunet + glintr100) in --models.
"""
import argparse
import re
import shlex
import subprocess
import sys

VARIANTS = ["baseline", "a_weak_join", "b_group_questions", "b_all_questions", "ab_all_questions"]


def run(args):
    env = f"FACE_EVAL_SETS={shlex.quote(','.join(args.sets))} STARBASE_ML_MODELS={shlex.quote(args.models)}"
    cargo = f"{env} cargo test -q -p starsheets-server --features ml --bins faces_eval -- --ignored --nocapture"
    if args.ssh:
        inner = f"cd {shlex.quote(args.remote_src)}/starsheets && {cargo}"
        cmd = ["ssh", args.ssh, f"docker exec {shlex.quote(args.container)} bash -c {shlex.quote(inner)}"]
    else:
        cmd = ["bash", "-c", f"cd starsheets && {cargo}"]
    out = subprocess.run(cmd, capture_output=True, text=True)
    lines = [l for l in out.stdout.splitlines() if l.startswith("EVAL ")]
    if not lines:
        sys.exit(f"no EVAL output (exit {out.returncode}):\n{out.stderr[-2000:]}")
    return lines


def parse(lines):
    rows = []
    for l in lines:
        kv = dict(re.findall(r"(\w+)=(\S+)", l))
        if "variant" in kv:
            rows.append(kv)
        else:
            print(l)
    return rows


def gate(rows):
    """0 wrong joins on every set, fewer entries than baseline, every question same-person on NASA."""
    by = {(r["set"], r["variant"]): r for r in rows}
    sets = sorted({r["set"] for r in rows})
    verdict = {}
    for v in VARIANTS[1:] + sorted({r["variant"] for r in rows if r["variant"].startswith("c_")}):
        ok, why = True, []
        for s in sets:
            r, b = by.get((s, v)), by.get((s, "baseline"))
            if not r or not b:
                continue
            if int(r["wrong_joins"]) > 0:
                ok = False; why.append(f"{s}: {r['wrong_joins']} wrong joins")
            if s == "nasa" and int(r["q_wrong"]) + int(r["q_unknown"]) > 0:
                ok = False; why.append(f"nasa: {r['q_wrong']} wrong / {r['q_unknown']} unclear questions")
        fewer = any(int(by[(s, v)]["entries"]) < int(by[(s, "baseline")]["entries"]) for s in sets if (s, v) in by)
        asks = any(int(by[(s, v)]["q_same"]) > 0 for s in sets if (s, v) in by)
        if not (fewer or asks):
            ok = False; why.append("no fewer entries and no right questions")
        verdict[v] = (ok, why)
    return verdict


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("sets", nargs="+", help="name=dir")
    ap.add_argument("--models", required=True)
    ap.add_argument("--ssh")
    ap.add_argument("--container", default="rust-build")
    ap.add_argument("--remote-src", default="/work/src")
    ap.add_argument("--lines", help="read EVAL lines from this file instead of running cargo")
    args = ap.parse_args()
    lines = open(args.lines).read().splitlines() if args.lines else run(args)
    rows = parse([l for l in lines if l.startswith("EVAL ")])
    print("| set | variant | entries | one-face | wrong joins | questions same / wrong | entries per person |")
    print("|---|---|---|---|---|---|---|")
    for r in rows:
        print(f"| {r['set']} | {r['variant']} | {r['entries']} | {r['one_face']} | {r['wrong_joins']} | {r['q_same']} / {r['q_wrong']} | {r['per_person']} |")
    print()
    for v, (ok, why) in gate(rows).items():
        print(f"GATE {v}: {'PASS' if ok else 'FAIL'} {'; '.join(why)}")


if __name__ == "__main__":
    main()
