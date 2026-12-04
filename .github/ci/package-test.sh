#!/usr/bin/env bash
# Builds the package a tester starts and starts it (`cargo xtask package-test`, TASKS item 253).
# The package's SHA-256 is this step's output `sha256`, which package.yml compares between hosts.
# The package itself goes nowhere: nothing here uploads or keeps it.
set -euo pipefail

qemu-system-x86_64 --version | sed -n 1p | tee -a "$GITHUB_STEP_SUMMARY"
said="$RUNNER_TEMP/package-test.txt"
cargo --locked xtask package-test | tee "$said"
sum=$(sed -n 's/^xtask: package: SHA-256 \([0-9a-f]\{64\}\)$/\1/p' "$said")
if [ -z "$sum" ]; then
  echo "::error::package-test did not say the package's SHA-256" >&2
  exit 1
fi
echo "sha256=$sum" >> "$GITHUB_OUTPUT"
