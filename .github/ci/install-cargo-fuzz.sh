#!/usr/bin/env bash
# Installs cargo-fuzz for `cargo xtask fuzz` in ci.yml's fuzz job (TASKS items 144 and 315;
# CLAUDE.md §60). It runs in CI alone: the development Mac installs the same release with
# `cargo install --locked`, and has no `sha256sum`.
#
# The crate is crates.io's, checked against the SHA-256 below before anything in it is read or
# built. It carries its own Cargo.lock, and `--locked` holds each of its dependencies to the
# checksum that lock names, so the whole tool rests on this one digest. cargo-fuzz runs before
# a finding is sealed and sees its input in the clear (SF-18), so it is pinned as cargo-deny is.
# The tests in developer-tools/xtask/src/fuzz.rs hold this file whole, line for line, against
# their own copy of it (role 16's condition IF1): change the two together.
set -euo pipefail

version=0.13.2
digest=5acfd01930e49823e58c30dd8012d3338a620377d7c7d4cc140ca4b2169400e2
registry='registry+https://github.com/rust-lang/crates.io-index'

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
crate="$work/cargo-fuzz-$version.crate"
curl -sSf --proto '=https' --tlsv1.2 --retry 3 -o "$crate" \
  "https://static.crates.io/crates/cargo-fuzz/cargo-fuzz-$version.crate"
echo "$digest  $crate" | sha256sum --check --strict
tar -xzf "$crate" -C "$work"
source="$work/cargo-fuzz-$version"

# Every package of its lock but itself comes from crates.io, with a checksum.
lock="$source/Cargo.lock"
packages=$(grep -c '^\[\[package\]\]$' "$lock")
from_crates_io=$(grep -cxF "source = \"$registry\"" "$lock")
checksums=$(grep -cE '^checksum = "[0-9a-f]{64}"$' "$lock")
sources=$(grep -c '^source = ' "$lock")
if [[ $((packages - 1)) -ne $from_crates_io || $sources -ne $from_crates_io || $checksums -ne $from_crates_io ]]; then
  echo "::error::cargo-fuzz $version's lock holds $packages packages: $sources with a source, $from_crates_io from crates.io, $checksums with a checksum" >&2
  exit 1
fi
echo "cargo-fuzz $version's lock: $from_crates_io dependencies, each from crates.io with a checksum"

cargo install --locked --path "$source"
installed=$(cargo fuzz --version)
if [[ $installed != "cargo-fuzz $version" ]]; then
  echo "::error::the installed tool is not cargo-fuzz $version: $installed" >&2
  exit 1
fi
