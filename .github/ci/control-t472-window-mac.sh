#!/usr/bin/env bash
# For the branch ci-control/t253 alone: a click in QEMU's window on a Mac, with the package's machine as it was
# and with a tablet, and what makes that window larger. Only the firmware runs in it.
set -uo pipefail

here=$GITHUB_WORKSPACE/.github/ci
swiftc -o "$RUNNER_TEMP/window" "$here/control-t472-window.swift" || exit 1
window() { "$RUNNER_TEMP/window" "$@" || true; }
share=$(brew --prefix qemu)/share/qemu
window screen

with() { # what, display, more of the machine
  echo "--- $1: -display $2 ${*:3}"
  qemu-system-x86_64 -machine q35,i8042=off -cpu max -m 256M -nodefaults -no-user-config -name 'Arnava OS' \
    -vga std -drive "if=pflash,format=raw,readonly=on,file=$share/edk2-x86_64-code.fd" "${@:3}" -display "$2" &
  machine=$!
  sleep 12
  window look
}
over() {
  kill $machine 2>/dev/null
  wait $machine 2>/dev/null
  sleep 1
}

tablet=(-device virtio-tablet-pci,disable-legacy=on)
with 'as it was' cocoa
window click
window away
window release
window away
over
for display in cocoa cocoa,show-cursor=on; do
  with 'with a tablet' "$display" "${tablet[@]}"
  window click
  window away
  window click
  window release
  window away
  over
done
with 'the window, made larger' cocoa "${tablet[@]}"
window menus
window fit
window green
window click
window away
over
with 'the window, the green button first' cocoa "${tablet[@]}"
window green
window fit
over
with 'zoom-to-fit from the start' cocoa,zoom-to-fit=on "${tablet[@]}"
window green
over
with 'full screen from the start' cocoa,full-screen=on,zoom-to-fit=on "${tablet[@]}"
over
exit 0
