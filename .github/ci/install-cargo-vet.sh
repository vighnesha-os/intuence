#!/usr/bin/env bash
# Installs cargo-vet for `cargo xtask vet` (owner item 422, TASKS item 214; CLAUDE.md §60). It is a
# host-only tool, on CI alone and never on the development Mac (item 422 (2)).
#
# The crate is crates.io's, checked against the SHA-256 below before anything in it is read or
# built. It carries its own Cargo.lock, and `--locked` holds each of its dependencies to the
# checksum that lock names, so the whole tool rests on this one digest. `cargo xtask vet-gate`
# holds the version and the digest to developer-tools/xtask/src/supply_chain/vet.rs.
set -euo pipefail

version=0.10.3
digest=173c2501643f10d4b4f1157da393d9dedb9c288f2ec8687c08bd5b71f89478d6
registry='registry+https://github.com/rust-lang/crates.io-index'

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
crate="$work/cargo-vet-$version.crate"
curl -sSf --proto '=https' --tlsv1.2 --retry 3 -o "$crate" \
  "https://static.crates.io/crates/cargo-vet/cargo-vet-$version.crate"
echo "$digest  $crate" | sha256sum --check --strict
tar -xzf "$crate" -C "$work"
source="$work/cargo-vet-$version"

# Every package of its lock but itself comes from crates.io, with a checksum.
lock="$source/Cargo.lock"
packages=$(grep -c '^\[\[package\]\]$' "$lock")
from_crates_io=$(grep -cxF "source = \"$registry\"" "$lock")
checksums=$(grep -cE '^checksum = "[0-9a-f]{64}"$' "$lock")
sources=$(grep -c '^source = ' "$lock")
if [[ $((packages - 1)) -ne $from_crates_io || $sources -ne $from_crates_io || $checksums -ne $from_crates_io ]]; then
  echo "::error::cargo-vet $version's lock holds $packages packages: $sources with a source, $from_crates_io from crates.io, $checksums with a checksum" >&2
  exit 1
fi
echo "cargo-vet $version's lock: $from_crates_io dependencies, each from crates.io with a checksum"

cargo install --locked --path "$source"
installed=$(cargo vet --version)
if [[ $installed != "cargo-vet $version" ]]; then
  echo "::error::the installed tool is not cargo-vet $version: $installed" >&2
  exit 1
fi
