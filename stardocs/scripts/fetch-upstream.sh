#!/usr/bin/env bash
# Fetches WordCraft at the commit in upstream.pin (our fork's "stardocs" branch) into
# upstream/wordcraft, then regenerates Cargo.toml from upstream's (scripts/gen-cargo.py), so
# our dependency versions and [patch.crates-io] block always match the engine we build.
# Safe to re-run. Edit WordCraft in the fork, never in upstream/.
set -euo pipefail
cd "$(dirname "$0")/.."
commit=$(sed -n 's/^commit = "\(.*\)"/\1/p' upstream.pin)
repo=$(sed -n 's/^repo = "\(.*\)"/\1/p' upstream.pin)
dir=upstream/wordcraft
if [ ! -d "$dir/.git" ]; then
  mkdir -p "$dir"
  git -C "$dir" init --quiet
  git -C "$dir" remote add origin "$repo"
fi
git -C "$dir" remote set-url origin "$repo"
git -C "$dir" fetch --quiet --depth 1 origin "$commit"
git -C "$dir" checkout --quiet --force FETCH_HEAD
git -C "$dir" clean --quiet -fdx
actual=$(git -C "$dir" rev-parse HEAD)
[ "$actual" = "$commit" ] || { echo "upstream is $actual, expected $commit" >&2; exit 1; }
# craft-proof embeds its Language data (hyphenation, spelling variants) at build time from
# CRAFT_I18N_DIR (set for every cargo/trunk build by .cargo/config.toml -> upstream/craft-i18n).
i18n_rev=$(tr -d '[:space:]' < "$dir/craft-i18n.rev")
i18n=upstream/craft-i18n
if [ ! -d "$i18n/.git" ]; then
  mkdir -p "$i18n"
  git -C "$i18n" init --quiet
  git -C "$i18n" remote add origin https://github.com/storytold/craft-i18n.git
fi
git -C "$i18n" fetch --quiet --depth 1 origin "$i18n_rev"
git -C "$i18n" checkout --quiet --force FETCH_HEAD
[ -f "$i18n/language-data/en-gb/spelling.dic" ] || { echo "craft-i18n $i18n_rev has no language-data/en-gb" >&2; exit 1; }
# Docs downloads the English dictionaries at run time (the shared /spell/<lang>/ files, app/src/dict.rs)
# instead of carrying them: empty the copies craft-proof would embed (about 1.6 MB of text in the
# app). An empty file embeds as "no dictionary"; the hyphenation and variant data stay.
for d in "$i18n"/language-data/en-*/; do
  for f in spelling.aff spelling.dic; do
    [ -f "$d$f" ] && : > "$d$f"
  done
done
python3 scripts/gen-cargo.py
[ -f Cargo.lock ] || cp "$dir/Cargo.lock" Cargo.lock
echo "upstream ready: WordCraft ${commit:0:12} (fork branch stardocs)"
