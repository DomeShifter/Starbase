#!/usr/bin/env bash
# Fails when an app builds its own version-history URL ("/history", "/versions/…") or defines its
# own `Version` row type instead of using the shared client
# (starsheets/crates/design/src/ui/version_client.rs: Req + request(), Listing, Version).
# Test asserts (which pin the shared URLs) are not checked. Card 163.
set -euo pipefail
cd "$(dirname "$0")/.."
dirs="starsheets/app/src stardocs/app/src slides/app/src"
url='"[^"]*(/versions/|/versions"|/history[?"/]|\{[a-z_0-9]*\}/history)'
hits=$(grep -rnE --include='*.rs' "$url|^\s*(pub )?struct Version\b" $dirs \
  | grep -vE '/(tests?|testhook)\.rs:|_tests\.rs:|assert' \
  | grep -vE '^[^:]*:[0-9]+:\s*//' || true)
if [ -n "$hits" ]; then
  echo "Hand-built version-history URLs or Version types found; use starbase_design::ui::version_client instead:"
  echo "$hits"
  exit 1
fi
echo "version urls: OK"
