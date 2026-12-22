#!/usr/bin/env bash
# Every app's Cargo.lock is complete: cargo must be able to use it as it is (--locked). Builds nothing (card 352).
#   scripts/check-lock-files.sh [APP ...]      starsheets stardocs slides by default; fetches the engines first
#   scripts/check-lock-files.sh --self-test    a Slides lock file without one of its packages must be refused (run the check first)
# Why: an incomplete file is filled in silently by any build without --locked, so Docs and Slides were built with other
# packages than the ones in the repository for weeks, and nobody saw it.
set -uo pipefail
cd "$(dirname "$0")/.."

# check APP: 0 complete, 1 incomplete, 2 cargo failed for another reason
check() {
  local out
  if out=$(cd "$1" && cargo metadata --locked --format-version 1 2>&1 >/dev/null); then echo "$1/Cargo.lock: complete"; return 0; fi
  sed 's/^/    /' <<<"$out" | tail -15
  if grep -q -- "--locked was passed" <<<"$out"; then
    echo "::error file=$1/Cargo.lock::$1/Cargo.lock does not match the Cargo.toml files. Repair: cd $1 && scripts/fetch-upstream.sh && cargo metadata --format-version 1 > /dev/null, then commit $1/Cargo.lock"
    return 1
  fi
  echo "::error file=$1/Cargo.lock::$1/Cargo.lock could not be checked: cargo's message is above"
  return 2
}

if [ "${1:-}" = --self-test ]; then
  lock=slides/Cargo.lock; good=$(mktemp); cp "$lock" "$good"; trap 'cp "$good" "$lock"; rm -f "$good"' EXIT
  python3 - "$lock" <<'PY' || exit 1
import pathlib, re, sys
p = pathlib.Path(sys.argv[1])
text, n = re.subn(r'\[\[package\]\]\nname = "starbase-templates"\n(?:.+\n)*\n?', "", p.read_text())
if n != 1:
    sys.exit(f"self-test: starbase-templates is {n} times in {p}, expected once")
p.write_text(text)
PY
  out=$(check slides); rc=$?
  if [ $rc = 1 ] && grep -q "Repair: cd slides" <<<"$out"; then echo "check-lock-files: self-test OK (a missing package is refused)"; exit 0; fi
  echo "${out//::error/error}"; echo "check-lock-files: self-test FAILED (result $rc, expected 1)"; exit 1
fi

[ $# -gt 0 ] || set -- starsheets stardocs slides
bad=0
for app in "$@"; do
  "$app/scripts/fetch-upstream.sh" || { echo "::error::$app: the engine could not be fetched, its lock file is NOT CHECKED"; bad=1; continue; }
  check "$app" || bad=1
done
exit $bad
