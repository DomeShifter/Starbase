#!/usr/bin/env bash
# Runs server tests over and over to catch a flaky one (card 233).
#   testing/stress.sh RUNS [cargo test args after --, e.g. "store:: playable:: --test-threads 64"]
# Prints one line per failing test per run, then a count of runs and failures per test.
# Build once first, then every run reuses the same test binary.
set -u
runs=${1:-50}
shift || true
cargo test -q -p starsheets-server --no-run 2>/dev/null || { echo "build failed"; exit 2; }
declare -A fails
nf=0
for i in $(seq "$runs"); do
    out=$(cargo test -q -p starsheets-server -- "$@" 2>&1)
    for t in $(printf '%s\n' "$out" | sed -n "s/^thread '\([^']*\)'.*panicked.*/\1/p" | sort -u); do
        fails[$t]=$(( ${fails[$t]:-0} + 1 )); nf=$((nf + 1))
        echo "run $i FAIL $t: $(printf '%s\n' "$out" | grep -A1 "thread '$t'" | sed -n 2p)"
    done
done
echo "runs=$runs"
[ "$nf" -eq 0 ] || for t in "${!fails[@]}"; do echo "failed ${fails[$t]}x $t"; done
[ "$nf" -eq 0 ]
