#!/usr/bin/env bash
# server-rebuild-time.sh: how long does the server take to rebuild after a ONE-FILE change? (card 379 slice S0)
#
#   testing/server-rebuild-time.sh --slot SLOT --out FILE [--runs N] [--scenarios "a b"] [--worktree DIR] [--dry] [--self-test]
#
# For each scenario it changes ONE file, then times (a) `cargo check -p starsheets-server --tests` and
# (b) `cargo test -p starsheets-server --no-run`, wall clock, N runs each. Scenarios are interleaved ABAB (round
# 1: every scenario once, round 2: every scenario again, ...), so box drift hits all of them equally.
# The commands run through the build runner given in REBUILD_RUNNER (called as: SLOT=<slot> $REBUILD_RUNNER "<command>" <worktree>;
# it must run the command in the slot's build environment, through the build gate, as the chain does). The stopwatch runs INSIDE
# the gated command, so the time is the compile only (no gate queue wait, no copy of the tree to the box).
# Change made: the file gets ONE marker comment line `// rebuild-meter <n>` at its end, replaced by a new number at
# every run and removed again when the script ends. Content-preserving (a comment); a plain `touch` is not used because the
# tree is copied to the box and cargo there goes by file time: an appended line is certain to be seen as a change.
# The scenario `none` changes nothing (baseline: what a no-op build costs).
# Idle test (helper rule 18): before every timed run the build box must be > 70% idle over 3 s (CPU counters of the
# build container's host); a busy box REFUSES at start, and marks a later run INVALID (kept in --out, left out of the table).
# Output: one table: scenario, metric, N valid, median, IQR (q3-q1), min, max (seconds). Raw lines go to --out:
#   <round> <scenario> <metric> <seconds|-> <VALID|INVALID|FAILED> [idle%]
# --dry: no box, no build: faked times and idle readings (for --self-test). --self-test: bash -n, table maths, ABAB order.
# This is a measuring tool only: no product code. A 2-run smoke is a smoke, not a result.
# Last updated: 2026-12-20 (warm-up round, neutral runner)
set -uo pipefail

SELF=$(readlink -f "$0")
SLOT=""; OUT=""; RUNS=12; DRY=0; ST=0
WT=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
ALL="photos-test photos-visible store main design none"
SCEN="$ALL"
IDLE_MIN=${IDLE_MIN:-70}
CHECK=${REBUILD_RUNNER:-}          # command that runs a shell command string on the build machine (see header)
IDLE_PREFIX=${BUILD_IDLE_PREFIX:-}  # command prefix that runs `sh -c ...` on the build machine; empty = this machine

usage() { sed -n '2,5p' "$SELF" >&2; exit 2; }
while [ $# -gt 0 ]; do
  case "$1" in
    --slot) SLOT=${2:-}; shift 2 ;;
    --out) OUT=${2:-}; shift 2 ;;
    --runs) RUNS=${2:-}; shift 2 ;;
    --scenarios) SCEN=${2:-}; shift 2 ;;
    --worktree) WT=${2:-}; shift 2 ;;
    --dry) DRY=1; shift ;;
    --self-test) ST=1; shift ;;
    *) usage ;;
  esac
done

# scenario -> file (relative to the worktree)
S=starsheets/crates/server/src
file_of() {
  case "$1" in
    photos-test) echo "$S/photos/best_copy_tests.rs" ;;
    photos-visible) echo "$S/photos/visible.rs" ;;
    store) echo "$S/store.rs" ;;
    main) echo "$S/main.rs" ;;
    design) echo "starsheets/crates/design/src/account.rs" ;;
    none) echo "" ;;
    *) echo "unknown scenario: $1" >&2; return 1 ;;
  esac
}
metric_cmd() {  # the two timed cargo commands
  case "$1" in
    check) echo "cargo check -p starsheets-server --tests" ;;
    build) echo "cargo test -p starsheets-server --no-run" ;;
  esac
}

# ---- statistics: input = seconds, one per line; output = "n median iqr min max" ----
stats() {
  sort -g | awk '{v[NR]=$1} END{
    n=NR; if(n==0){print "0 - - - -"; exit}
    q1=pct(0.25); q2=pct(0.5); q3=pct(0.75);
    printf "%d %.1f %.1f %.1f %.1f\n", n, q2, q3-q1, v[1], v[n] }
    function pct(p,  h,lo,hi){ h=(n-1)*p+1; lo=int(h); hi=(lo<n)?lo+1:lo; return v[lo]+(h-lo)*(v[hi]-v[lo]) }'
}

# ---- the table, from the raw file ----
table() {  # $1 = raw file, $2 = scenarios
  echo "Round 1 of every scenario is a discarded WARM-UP (first build of a slot is not comparable); N counts the VALID runs after it."
  printf '%-16s %-6s %3s %9s %8s %8s %8s   (seconds)\n' scenario metric N median IQR min max
  local sc m n med iqr mn mx bad
  for sc in $2; do for m in check build; do
    read -r n med iqr mn mx < <(awk -v s="$sc" -v m="$m" '$2==s && $3==m && $5=="VALID"{print $4}' "$1" | stats)
    bad=$(awk -v s="$sc" -v m="$m" '$2==s && $3==m && $5!="VALID" && $5!="WARMUP"' "$1" | wc -l)
    printf '%-16s %-6s %3s %9s %8s %8s %8s%s\n' "$sc" "$m" "$n" "$med" "$iqr" "$mn" "$mx" "$([ "$bad" -gt 0 ] && echo "   ($bad INVALID/FAILED, left out)")"
  done; done
}

# ---- the box ----
idle_pct() {  # CPU idle % of the build container over 3 s, integer; empty = unreadable
  if [ "$DRY" = 1 ]; then echo "${FAKE_IDLE:-95}"; return; fi
  $IDLE_PREFIX sh -c 'a=$(head -1 /proc/stat); sleep 3; b=$(head -1 /proc/stat); echo "$a $b"' 2>/dev/null |
    awk 'NF>=22{ for(i=2;i<=11;i++){t0+=$i; t1+=$(i+11)} i0=$5+$6; i1=$16+$17; if(t1>t0) printf "%d", 100*(i1-i0)/(t1-t0) }'
}
is_idle() { local p; p=$(idle_pct); [ -n "$p" ] && [ "$p" -ge "$IDLE_MIN" ] && { LASTIDLE=$p; return 0; }; LASTIDLE=${p:-unreadable}; return 1; }

# ---- timing one command; prints seconds or "-" ; exit 1 when the command failed ----
FAKE_N=0
time_cmd() {  # $1 = scenario, $2 = metric
  local cmd out ms rc
  if [ "$DRY" = 1 ]; then
    FAKE_N=$((FAKE_N+1)); echo "$(( (FAKE_N*37 % 23) + 10 )).0"; return 0   # deterministic fake: 10..32 s
  fi
  cmd=$(metric_cmd "$2")
  out=$(SLOT=$SLOT "$CHECK" "s=\$(date +%s%N); $cmd >/tmp/rebuild-meter-$SLOT.log 2>&1; rc=\$?; e=\$(date +%s%N); echo SBT \$(( (e-s)/1000000 )) \$rc; [ \$rc = 0 ] || tail -5 /tmp/rebuild-meter-$SLOT.log" "$WT" 2>&1)
  ms=$(printf '%s\n' "$out" | awk '$1=="SBT"{print $2}' | tail -1); rc=$(printf '%s\n' "$out" | awk '$1=="SBT"{print $3}' | tail -1)
  if [ -z "$ms" ] || [ "${rc:-1}" != 0 ]; then printf '%s\n' "$out" | tail -8 >&2; echo "-"; return 1; fi
  awk -v m="$ms" 'BEGIN{printf "%.1f\n", m/1000}'
}

# ---- the one-file change ----
MARK="// rebuild-meter"
touch_file() {  # $1 = scenario, $2 = round number
  local f; f=$(file_of "$1") || return 1
  [ -z "$f" ] && return 0
  [ "$DRY" = 1 ] && return 0
  [ -f "$WT/$f" ] || { echo "missing file: $WT/$f" >&2; return 1; }
  grep -v "^$MARK " "$WT/$f" > "$WT/$f.rm$$" && printf '%s %s\n' "$MARK" "$2" >> "$WT/$f.rm$$" && cat "$WT/$f.rm$$" > "$WT/$f"; local rc=$?
  rm -f "$WT/$f.rm$$"; return $rc
}
cleanup() {
  [ "$DRY" = 1 ] && return 0
  local sc f
  for sc in $SCEN; do f=$(file_of "$sc" 2>/dev/null); [ -n "$f" ] && [ -f "$WT/$f" ] && { grep -v "^$MARK " "$WT/$f" > "$WT/$f.rm$$" && cat "$WT/$f.rm$$" > "$WT/$f"; rm -f "$WT/$f.rm$$"; }; done
  return 0
}

# ---- the run ----
run() {
  [ -n "$OUT" ] || { echo "--out FILE is required" >&2; exit 2; }
  [ "$DRY" = 1 ] || [ -n "$SLOT" ] || { echo "--slot SLOT is required (helper rule 10)" >&2; exit 2; }
  case "$RUNS" in ''|*[!0-9]*|0) echo "--runs must be a number > 0" >&2; exit 2 ;; esac
  local sc; for sc in $SCEN; do file_of "$sc" >/dev/null || exit 2; done
  if ! is_idle; then echo "REFUSED: the build box is not idle (idle ${LASTIDLE}%, needs >= ${IDLE_MIN}%); rule 18" >&2; exit 75; fi
  : > "$OUT"; trap cleanup EXIT
  local r m t v
  echo "rebuild meter: slot=${SLOT:-dry} runs=$RUNS scenarios=[$SCEN] order=ABAB (every scenario once per round)$([ "$DRY" = 1 ] && echo ' DRY')" >&2
  [ "$DRY" = 1 ] || [ -n "$CHECK" ] || { echo "REBUILD_RUNNER is required (see header)" >&2; exit 2; }
  for r in $(seq 0 "$RUNS"); do   # round 0 = the warm-up, discarded
    for sc in $SCEN; do
      touch_file "$sc" "$r" || { echo "$r $sc - - FAILED" >> "$OUT"; continue; }
      for m in check build; do
        if is_idle; then v=VALID; else v=INVALID; fi
        if t=$(time_cmd "$sc" "$m"); then :; else v=FAILED; fi
        [ "$r" = 0 ] && [ "$v" = VALID ] && v=WARMUP
        echo "$r $sc $m $t $v $LASTIDLE" >> "$OUT"
      done
    done
    echo "round $r/$RUNS done$([ "$r" = 0 ] && echo ' (warm-up, discarded)')" >&2
  done
  table "$OUT" "$SCEN"
}

# ---- self-test ----
selftest() {
  local d fails=0 t; d=$(mktemp -d "${TMPDIR:-/tmp}/rebuild-meter-st.XXXXXX") || exit 2
  ok() { if [ "$2" = "$3" ]; then echo "  ok   $1"; else echo "  FAIL $1: got '$2' want '$3'"; fails=$((fails+1)); fi; }
  bash -n "$SELF" && echo "  ok   bash -n" || fails=$((fails+1))
  # table maths on a known list: 1..9 -> median 5, q1 3, q3 7, IQR 4, min 1, max 9 (linear interpolation)
  ok "stats 1..9" "$(seq 1 9 | stats)" "9 5.0 4.0 1.0 9.0"
  ok "stats 1 2 3 4 (interpolated)" "$(printf '4\n1\n3\n2\n' | stats)" "4 2.5 1.5 1.0 4.0"
  ok "stats one value" "$(echo 7 | stats)" "1 7.0 0.0 7.0 7.0"
  # the dry run: order is ABAB, N runs, both metrics; INVALID runs are left out of N
  "$SELF" --dry --runs 3 --scenarios "photos-test store none" --out "$d/raw" 2> "$d/err" > "$d/table"; ok "dry run exit" "$?" "0"
  ok "dry: lines (1 warm-up + 3 rounds)" "$(wc -l < "$d/raw")" "24"
  ok "dry: warm-up round 0 only, tagged WARMUP" "$(awk '$5=="WARMUP"{printf "%s", $1}' "$d/raw")" "000000"
  ok "dry: warm-up never VALID" "$(awk '$1==0 && $5=="VALID"' "$d/raw" | wc -l)" "0"
  ok "dry: ABAB order" "$(awk '$3=="check"{printf "%s ", $2}' "$d/raw")" "photos-test store none photos-test store none photos-test store none photos-test store none "
  ok "dry: rounds in order" "$(awk '$3=="check"{printf "%s", $1}' "$d/raw")" "000111222333"
  ok "dry: N per row" "$(awk 'NR>2{printf "%s ", $3}' "$d/table")" "3 3 3 3 3 3 "
  sed -i 's/^2 store check \([0-9.]*\) VALID/2 store check \1 INVALID/' "$d/raw"
  t=$(table "$d/raw" "store" | awk '$2=="check"{print $3}'); ok "INVALID run left out of N" "$t" "2"
  # a busy box refuses (exit 75) and writes nothing
  FAKE_IDLE=40 "$SELF" --dry --runs 1 --scenarios none --out "$d/raw2" >/dev/null 2>&1; ok "busy box refuses" "$?" "75"
  # a failed measurement is shown as FAILED, not as a time of 0
  # (the real path needs a box; the marker logic is covered by the --smoke on the build box)
  rm -rf "$d"
  [ $fails = 0 ] && { echo "SELF-TEST PASS"; exit 0; } || { echo "SELF-TEST FAIL ($fails)"; exit 1; }
}

[ "$ST" = 1 ] && selftest
run
