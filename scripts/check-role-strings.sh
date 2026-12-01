#!/usr/bin/env bash
# Fails when app code compares a role word by hand ("view", "editor", "owner"…) instead of using
# the shared starbase_design::Role (starsheets/crates/design/src/role.rs). The server's own
# sharing::Role, tests and display-only tables are not checked.
set -euo pipefail
cd "$(dirname "$0")/.."
words='view|viewer|comment|commenter|edit|editor|owner|manager'
pat="(\\b(role|you)\\b[^;]*(==|!=) *(Some\\()?\"($words)\")|(matches!\\([^;]*\\b(role|you)\\b[^;]*\"($words)\" *\\|)"
hits=$(grep -rnE --include='*.rs' "$pat" starsheets/app/src stardocs/app/src slides/app/src \
  | grep -vE '/(tests?|testhook)\.rs:|assert' || true)
if [ -n "$hits" ]; then
  echo "Hand-rolled role checks found; use starbase_design::Role instead:"
  echo "$hits"
  exit 1
fi
echo "role strings: OK"
