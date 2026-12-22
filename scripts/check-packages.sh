#!/usr/bin/env bash
# Checks the packages in our three Cargo.lock files against the RustSec list of known problems, with cargo-audit.
#   scripts/check-packages.sh              all three; exit 1 when a package has a known vulnerability
#   scripts/check-packages.sh --self-test  a lock file with a known-bad package must be reported
# Needs cargo-audit on the PATH. Unmaintained and withdrawn packages are listed but do not fail the check.
# With GITHUB_STEP_SUMMARY set (a workflow run) the result also goes into the run's summary.
set -uo pipefail
cd "$(dirname "$0")/.."
summary=${GITHUB_STEP_SUMMARY:-/dev/null}
command -v cargo-audit >/dev/null || { echo "cargo-audit is not installed" >&2; exit 2; }

if [ "${1:-}" = --self-test ]; then
  dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
  cat > "$dir/Cargo.lock" <<'LOCK'
version = 4

[[package]]
name = "smallvec"
version = "1.6.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
LOCK
  out=$(cargo-audit audit --color never --file "$dir/Cargo.lock" 2>&1); rc=$?
  if [ $rc = 1 ] && grep -q "RUSTSEC-2021-0003" <<<"$out"; then echo "check-packages: self-test OK (smallvec 1.6.0 reported)"; exit 0; fi
  echo "$out"; echo "check-packages: self-test FAILED (exit $rc): smallvec 1.6.0 has RUSTSEC-2021-0003 and was not reported" >&2; exit 1
fi

bad=0
echo "## Known problems" >> "$summary"
for app in starsheets stardocs slides; do
  out=$(cargo-audit audit --color never --file "$app/Cargo.lock" 2>&1); rc=$?
  # Exit 1 is also what a failed download of the list gives, so "clear" and "found" both need the scan's own words.
  if ! grep -q "Scanning $app/Cargo.lock for vulnerabilities" <<<"$out"; then verdict="NOT CHECKED (cargo-audit exit $rc)"; bad=1
  elif [ $rc = 0 ]; then verdict="no known vulnerability"
  else verdict="KNOWN VULNERABILITY"; bad=1; fi
  echo "=== $app/Cargo.lock: $verdict"; echo "$out"
  { echo "- **$app/Cargo.lock**: $verdict"; echo; echo "<details><summary>Details</summary>"; echo; echo '```'; echo "$out"; echo '```'; echo "</details>"; echo; } >> "$summary"
done
exit $bad
