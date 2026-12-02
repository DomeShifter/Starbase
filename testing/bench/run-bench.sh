#!/usr/bin/env bash
# Big-library bench (card 190): build the fake library, or time a test server against it.
# Never production: the server is a fresh test server the browser kit starts on the build box,
# with the bench library mounted read-write as the bench account's "Pictures" folder.
#
#   testing/bench/run-bench.sh gen 18k              build (or check) the 18k library on the bench share
#   testing/bench/run-bench.sh run 18k [--accept]   start a test server, run bench.py, print the table
#   testing/bench/run-bench.sh start 18k [--accept] the same, detached: survives the calling session ending;
#                                                   progress lines go to $BENCH_LOG (default below)
#
# Heavy work is capped: generator and bench client run under systemd on the build box (memory cap, idle
# disk priority); the test server keeps its own container memory cap. The bench client runs there as
# its own transient service, so a dropped ssh connection does not kill a multi-hour run; this script
# only relays its progress lines. A wait fails only after 10 min without progress (bench.py --stall).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cmd=${1:?gen|run}; size=${2:-18k}; shift 2 || true
. ~/.claude/tools/starbase-browser-kit
lib=/srv/bench-share/lib-$size
caps="-p MemoryMax=1G -p MemorySwapMax=0 -p IOSchedulingClass=idle -p Nice=10"
cap="systemd-run --quiet --scope $caps"
log=${BENCH_LOG:-$HOME/.cache/starbase/jobs/bench-$size.log}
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
    d=/tmp/bench-$SBK_TESTN unit=bench-$SBK_TESTN
    sbk_ct105 "systemctl stop $unit 2>/dev/null; systemctl reset-failed $unit 2>/dev/null; rm -f $d/rc $d/bench.log; \
      systemd-run --quiet --expand-environment=no --unit=$unit --collect $caps -p WorkingDirectory=$d bash -c 'python3 -I bench.py \
      --container sstest$SBK_TESTN --port $SBK_PORT --size $size --commit $commit --out result.json $* >bench.log 2>&1; echo \$? >rc'"
    trap 'sbk_ct105 "systemctl stop $unit" 2>/dev/null || true; sbk_cleanup' EXIT INT TERM HUP
    seen=0
    while :; do  # relay new progress lines every minute until the bench writes its exit code
      sleep 60
      out=$(sbk_ct105 "tail -n +$((seen + 1)) $d/bench.log 2>/dev/null; echo; cat $d/rc 2>/dev/null || echo running") || continue
      body=$(printf '%s\n' "$out" | sed '$d' | sed '$d'); st=$(printf '%s\n' "$out" | tail -1)
      [ -n "$body" ] && { printf '%s\n' "$body"; seen=$((seen + $(printf '%s\n' "$body" | wc -l))); }
      [ "$st" = running ] || { rc=$st; break; }
    done
    mkdir -p "$SB_HOME/jobs/bench-$size"
    sbk_ct105 "cat /tmp/bench-$SBK_TESTN/result.json" > "$SB_HOME/jobs/bench-$size/result.json" || true
    if [[ " $* " == *" --accept "* ]]; then sbk_ct105 "cat /tmp/bench-$SBK_TESTN/budgets.json" > "$here/budgets.json"; fi
    exit "${rc:-0}"
    ;;
  start)
    mkdir -p "$(dirname "$log")"
    setsid nohup "$0" run "$size" "$@" >>"$log" 2>&1 </dev/null &
    echo "started (pid $!), progress: tail -f $log"
    ;;
  *) echo "usage: $0 gen|run|start SIZE [--accept]" >&2; exit 2 ;;
esac
