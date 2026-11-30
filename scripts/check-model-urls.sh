#!/usr/bin/env bash
# Fails if any model download address in the Photos server code is missing (not answering 200).
# Run from anywhere: scripts/check-model-urls.sh [rust-file ...]  (default: every .rs under photos/)
# Checks only the lines `url: "https://...onnx|.bin"` and `const ..._URL: &str = "https://..."` that
# point at a downloadable file (a release asset or a pinned file), not the human "see also" pages.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
files=("$@")
[ ${#files[@]} -eq 0 ] && files=("$root"/starsheets/crates/server/src/photos/*.rs)
mapfile -t urls < <(grep -hoE 'https://[A-Za-z0-9._~:/?#@!$&*+,;=%-]+\.(onnx|bin)' "${files[@]}" | grep -vE "^https://example\.(org|com)/" | sort -u)
[ ${#urls[@]} -gt 0 ] || { echo "FAIL: no model addresses found in ${files[*]}"; exit 2; }
bad=0
for u in "${urls[@]}"; do
  code=$(curl -sIL -o /dev/null -w '%{http_code}' --retry 3 --retry-delay 5 "$u")
  if [ "$code" = 200 ]; then echo "ok   $code $u"; else echo "FAIL $code $u"; bad=$((bad + 1)); fi
done
[ "$bad" -eq 0 ] && echo "all ${#urls[@]} model addresses answer 200" || { echo "$bad of ${#urls[@]} model addresses are missing"; exit 1; }
