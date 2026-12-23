#!/usr/bin/env bash
# No empty file may be committed in the repository's top folder (card 508): an empty file named FAILED
# lay there from 6 Dec 2026, made by a shell redirect of a failed run and swept up by `git add -A`.
#   scripts/check-no-stray-files.sh             checks the files git tracks in the top folder
#   scripts/check-no-stray-files.sh --self-test an empty file there must be refused, a real one accepted
set -uo pipefail
cd "$(dirname "$0")/.."

# stray DIR: prints each empty tracked file directly in DIR (git's own list, so ignored files never count)
stray() { git ls-files -z -- "$1" | while IFS= read -r -d '' f; do
  case "${f#"$1"}" in */*) continue ;; esac
  [ -f "$f" ] && [ ! -s "$f" ] && echo "$f"
done; }

if [ "${1:-}" = "--self-test" ]; then
  t=$(mktemp -d) && git init -q "$t" && cp "$0" "$t/check.sh" && cd "$t" || exit 1
  : > FAILED; echo x > README.md; git add -A
  out=$(stray ./ 2>&1); [ "$out" = "FAILED" ] || { echo "self-test FAILED: expected FAILED, got '$out'"; exit 1; }
  rm -f FAILED; git add -A
  [ -z "$(stray ./)" ] || { echo "self-test FAILED: a real file was refused"; exit 1; }
  echo "check-no-stray-files: self-test ok"; exit 0
fi

bad=$(stray ./)
if [ -n "$bad" ]; then
  echo "check-no-stray-files: empty file(s) committed in the top folder:"; echo "$bad" | sed 's/^/  /'
  echo "Remove them (git rm) and find the command that wrote them."; exit 1
fi
echo "check-no-stray-files: ok"
