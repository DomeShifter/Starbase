#!/usr/bin/env bash
# Big-library bench (card 190): build the fake library, or time a test server against it.
# Never production: the server is a fresh test server the browser kit starts on the build box,
# with the bench library mounted read-write as the bench account's "Pictures" folder.
#
#   testing/bench/run-bench.sh gen 18k              build (or check) the 18k library on the bench share
#   testing/bench/run-bench.sh run 18k [--accept]   start a test server, run bench.py, print the table
#
# Heavy work is capped: generator and bench client run in a systemd scope (memory cap, idle disk
# priority); the test server keeps its own container memory cap.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cmd=${1:?gen|run}; size=${2:-18k}; shift 2 || true
. ~/.claude/tools/starbase-browser-kit
lib=/srv/bench-share/lib-$size
cap="systemd-run --quiet --scope -p MemoryMax=1G -p MemorySwapMax=0 ionice -c3 nice -n 10"
ship() {  # copy the bench scripts to the build box
  tar -C "$here" -cf - genlib.py bench.py budgets.json | sbk_ct105 "rm -rf /tmp/bench-$1 && mkdir -p /tmp/bench-$1 && tar -C /tmp/bench-$1 -xf -"
}
case $cmd in
  gen)
    ship gen
    sbk_ct105 "cd /tmp/bench-gen && $cap python3 -I genlib.py --size $size && python3 -I genlib.py --size $size --check"
    ;;
  run)
    # The server sees the library inside the bench account's files, with Photos workers as production.
    export SSTEST_ENV="-v $lib:/data/bench/Pictures -e STARBASE_PHOTOS_WORKERS=${BENCH_WORKERS:-2}"
    sbk_start "bench-$size"
    ship "$SBK_TESTN"
    commit=$(git -C "$here" rev-parse --short HEAD)
    sbk_ct105 "cd /tmp/bench-$SBK_TESTN && $cap python3 -I bench.py --container sstest$SBK_TESTN --port $SBK_PORT \
      --size $size --commit $commit --out result.json $*" || rc=$?
    mkdir -p "$SB_HOME/jobs/bench-$size"
    sbk_ct105 "cat /tmp/bench-$SBK_TESTN/result.json" > "$SB_HOME/jobs/bench-$size/result.json" || true
    if [[ " $* " == *" --accept "* ]]; then sbk_ct105 "cat /tmp/bench-$SBK_TESTN/budgets.json" > "$here/budgets.json"; fi
    exit "${rc:-0}"
    ;;
  *) echo "usage: $0 gen|run SIZE [--accept]" >&2; exit 2 ;;
esac
