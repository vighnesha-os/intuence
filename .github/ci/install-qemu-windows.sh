#!/usr/bin/env bash
# Installs QEMU on a Windows runner, as START-HERE.txt tells a tester (TASKS item 253, P4): the
# installer that QEMU's download page (https://www.qemu.org/download/) leads to, by one name and one
# hash. It is made by Stefan Weil from QEMU's source (GPL 2; docs/engineering/SOURCE_PROVENANCE.md),
# and the site publishes a SHA-512 beside it and no other hash. That site has releases alone and
# none of their later fixes, so this is 11.1.0 where the other jobs have 11.1.3.
#
# It runs on a machine that GitHub throws away after the job, and nothing of it is in the package.
set -euo pipefail

name=qemu-w64-setup-20260811.exe
sha512=5bcf9eed634e8575a37b74f445af41a2fe4106da512d0c30c368301d4c105037fdfab40a5287367a28a957624cddebbc8c07e16c88ab6634f554cdf3d16bf543

file=$(cygpath -u "$RUNNER_TEMP")/$name
curl --fail --silent --show-error --location --proto '=https' --retry 3 --max-time 900 \
  --output "$file" "https://qemu.weilnetz.de/w64/2026/$name"
echo "$sha512 *$file" | sha512sum --check --strict -
echo "SHA-256, for the records: $(sha256sum "$file" | cut -d ' ' -f 1)"

# `/S` installs it where its window would propose, with no window. Git's bash would take it for a path.
MSYS2_ARG_CONV_EXCL='*' "$file" /S
qemu='/c/Program Files/qemu/qemu-system-x86_64.exe'
for _ in $(seq 60); do
  [[ -x $qemu ]] && break
  sleep 2
done
"$qemu" --version
