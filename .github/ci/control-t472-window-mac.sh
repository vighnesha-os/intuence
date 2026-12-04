#!/usr/bin/env bash
# For the branch ci-control/t253 alone: a click in QEMU's window on a Mac, with the package's machine as it was
# and with a tablet, and what makes that window larger. Only the firmware runs in it. It runs on GitHub's runners
# alone, and never on a person's Mac: it takes pictures of the screen (control-t472-window.swift says how).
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
window pointer
for machine in 'as it was' 'with a tablet' 'with a tablet, and its pointer shown'; do
  case $machine in
    'as it was') with "$machine" cocoa ;;
    'with a tablet') with "$machine" cocoa "${tablet[@]}" ;;
    *) with "$machine" cocoa,show-cursor=on "${tablet[@]}" ;;
  esac
  window click
  window pointer
  window click
  window pointer
  window hand
  window away
  window pointer
  window click
  window release
  window pointer
  window hand
  over
done
with 'the window, made larger, and back' cocoa,show-cursor=on "${tablet[@]}"
window fit
window green
window click
window pointer
window green
over
exit 0
