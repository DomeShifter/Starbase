#!/usr/bin/env bash
# Prints the Rust version in rust-toolchain.toml (e.g. 1.100.0); fails when there is none or it is not a plain version.
set -euo pipefail
file="$(dirname "$0")/../rust-toolchain.toml"
version=$(tr -d '\r' < "$file" | sed -n 's/^channel = "\([0-9]*\.[0-9]*\.[0-9]*\)"$/\1/p')
[ -n "$version" ] || { echo "rust-toolchain.toml: no line like channel = \"1.2.3\"" >&2; exit 1; }
echo "$version"
