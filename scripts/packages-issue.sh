#!/usr/bin/env bash
# After a red weekly run (packages.yml): opens the one GitHub issue about it, or updates it while it is still open (card 352).
#   packages-issue.sh REPORT RUN_URL   REPORT may be missing: then the run stopped before the check was done
#   packages-issue.sh --self-test      with a stand-in for gh
# Needs GH_TOKEN (issues: write) and GH_REPO.
set -euo pipefail
title="Weekly package check needs a look"

if [ "${1:-}" = --self-test ]; then
  dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
  printf '#!/bin/sh\necho "$*" >> "%s/calls"\ncase "$2" in list) cat "%s/open";; esac\n' "$dir" "$dir" > "$dir/gh"; chmod +x "$dir/gh"
  export PATH="$dir:$PATH"; echo "- zip" > "$dir/report"
  : > "$dir/open"; : > "$dir/calls"; "$0" "$dir/report" url > /dev/null
  grep -q "^issue create" "$dir/calls" && ! grep -q "^issue edit" "$dir/calls" || { echo "no open issue: one must be opened"; exit 1; }
  echo 7 > "$dir/open"; : > "$dir/calls"; "$0" "$dir/missing" url > /dev/null
  grep -q "^issue edit 7 " "$dir/calls" && grep -q "^issue comment 7 " "$dir/calls" && ! grep -q "^issue create" "$dir/calls" || { echo "open issue 7: it must be updated"; exit 1; }
  echo "packages-issue: self-test OK"; exit 0
fi

report=$1 url=$2
body=$(mktemp); trap 'rm -f "$body"' EXIT
{
  if [ -s "$report" ]; then cat "$report"; else echo "The run stopped before the packages were checked."; fi
  printf '\nLast red run: %s\n\nWhat to do: CONTRIBUTING.md, "Outdated and unsafe packages". Close this when the weekly check is green again.\n' "$url"
} > "$body"
# Only an issue this workflow opened itself, never someone else's with the same title.
number=$(gh issue list --state open --author "app/github-actions" --limit 100 --json number,title --jq "[.[] | select(.title == \"$title\")][0].number // empty")
if [ -n "$number" ]; then
  gh issue edit "$number" --body-file "$body"
  gh issue comment "$number" --body "Still red: $url"
else
  gh issue create --title "$title" --body-file "$body"
fi
