#!/usr/bin/env bash
# Builds the package a tester starts and starts it (`cargo xtask package-test`, TASKS item 253).
# The package's SHA-256 is this step's output `sha256`, which package.yml compares between hosts.
# The package itself goes nowhere: nothing here uploads or keeps it.
set -euo pipefail

# The installer for Windows puts QEMU in no PATH, and the start file knows its folder.
qemu=$(command -v qemu-system-x86_64 || echo '/c/Program Files/qemu/qemu-system-x86_64.exe')
"$qemu" --version | sed -n 1p | tee -a "$GITHUB_STEP_SUMMARY"
said=$RUNNER_TEMP/package-test.txt
cargo --locked xtask package-test | tee "$said"
sum=$(sed -n 's/^xtask: package: SHA-256 \([0-9a-f]\{64\}\)$/\1/p' "$said")
if [ -z "$sum" ]; then
  echo "::error::package-test did not say the package's SHA-256" >&2
  exit 1
fi
echo "sha256=$sum" >> "$GITHUB_OUTPUT"
