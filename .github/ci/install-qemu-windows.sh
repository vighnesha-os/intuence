#!/usr/bin/env bash
# Installs QEMU 11.1.0 on a Windows runner, as START-HERE.txt tells a tester (TASKS item 253, P4):
# the installer that QEMU's download page (https://www.qemu.org/download/) leads to, by one name and
# both of its published hashes. It is made by Stefan Weil from QEMU's source (GPL 2;
# docs/engineering/SOURCE_PROVENANCE.md).
#
# - The SHA-512 is beside the file on its own site. ScoopInstaller/Main has the same one.
# - The SHA-256 is in microsoft/winget-pkgs, for this very address: QEMU 11.1.0's installer manifest at
#   commit 02c9c16f7669b3683e8dae6db8addcaccd141209.
#
# The site has releases alone and none of their later fixes, so this is 11.1.0 where the other jobs
# have 11.1.3.
#
# It runs on a machine that GitHub throws away after the job, and nothing of it is in the package.
set -euo pipefail

name=qemu-w64-setup-20260811.exe
sha512=5bcf9eed634e8575a37b74f445af41a2fe4106da512d0c30c368301d4c105037fdfab40a5287367a28a957624cddebbc8c07e16c88ab6634f554cdf3d16bf543
sha256=f98a8aeb5f7faea9765b6dee28316c266cd179d80354a2fed8e50176f9a2e59f

file=$(cygpath -u "$RUNNER_TEMP")/$name
curl --fail --silent --show-error --location --proto '=https' --retry 3 --max-time 900 \
  --output "$file" "https://qemu.weilnetz.de/w64/2026/$name"
echo "$sha512 *$file" | sha512sum --check --strict -
echo "$sha256 *$file" | sha256sum --check --strict -

# `/S` installs it where its window would propose, with no window. Git's bash would take it for a path.
MSYS2_ARG_CONV_EXCL='*' "$file" /S
qemu='/c/Program Files/qemu/qemu-system-x86_64.exe'
for _ in $(seq 60); do
  [[ -x $qemu ]] && break
  sleep 2
done
echo "installed from https://qemu.weilnetz.de/w64/2026/$name:"
"$qemu" --version
