#!/usr/bin/env bash
# For the branch ci-control/t253 alone: a click in QEMU's GTK window on Ubuntu, with the package's machine as it
# was and with a tablet, and what makes that window larger. Only the firmware runs in it, on a screen that exists
# in memory alone.
set -uo pipefail

export DISPLAY=:9
Xvfb :9 -screen 0 1920x1200x24 >/dev/null 2>&1 &
sleep 2
openbox >/dev/null 2>&1 &
sleep 2

# Whether the pointer's picture has anything in it: a program can hide it above its own window.
shown() {
  python3 - <<'P'
import ctypes
x = ctypes.CDLL("libX11.so.6"); f = ctypes.CDLL("libXfixes.so.3")
class Image(ctypes.Structure):
    _fields_ = [("x", ctypes.c_short), ("y", ctypes.c_short), ("width", ctypes.c_ushort), ("height", ctypes.c_ushort),
                ("xhot", ctypes.c_ushort), ("yhot", ctypes.c_ushort), ("serial", ctypes.c_ulong),
                ("pixels", ctypes.POINTER(ctypes.c_ulong)), ("atom", ctypes.c_ulong), ("name", ctypes.c_char_p)]
x.XOpenDisplay.restype = ctypes.c_void_p
f.XFixesGetCursorImage.argtypes = [ctypes.c_void_p]
f.XFixesGetCursorImage.restype = ctypes.POINTER(Image)
d = x.XOpenDisplay(None)
image = f.XFixesGetCursorImage(d).contents
seen = sum((image.pixels[i] >> 24) & 255 > 0 for i in range(image.width * image.height))
print("pointer's picture: %d pixels" % seen)
P
}
look() {
  local id place
  id=$(xdotool search --name 'Arnava OS' 2>/dev/null | while read -r w; do
    xwininfo -id "$w" 2>/dev/null | grep -q IsViewable && echo "$w"; done | tail -1)
  place=$(xdotool getwindowgeometry "$id" 2>/dev/null | sed -n 's/^ *\(Position\|Geometry\): /\1 /p' | paste -sd' ')
  echo "$1: '$(xdotool getwindowname "$id" 2>/dev/null)', $place; $(xdotool getmouselocation 2>/dev/null | cut -d' ' -f1-2), $(shown)"
  window=$id
}
click() {
  local X Y WIDTH HEIGHT SCREEN WINDOW
  eval "$(xdotool getwindowgeometry --shell "$window")"
  xdotool windowactivate "$window" 2>/dev/null
  xdotool mousemove $((X + WIDTH / 2)) $((Y + HEIGHT / 2))
  sleep 0.5
  look 'before the click'
  xdotool click 1
  sleep 1
  look 'after the click'
}
away() {
  for _ in $(seq 150); do xdotool mousemove_relative -- -10 -7; sleep 0.02; done
  look 'after a long movement to the upper left'
}
keys() {
  xdotool key "$1"
  sleep 1.5
  look "after $1"
}
with() {
  echo "--- $1: -display $2 ${*:3}"
  qemu-system-x86_64 -machine q35,i8042=off -cpu max -m 256M -nodefaults -no-user-config -name 'Arnava OS' \
    -vga std -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd "${@:3}" -display "$2" &
  machine=$!
  sleep 12
  look now
}
over() {
  kill $machine 2>/dev/null
  wait $machine 2>/dev/null
  sleep 1
}

tablet=(-device virtio-tablet-pci,disable-legacy=on)
with 'as it was' gtk
click
away
keys ctrl+alt+g
away
over
for display in gtk gtk,show-cursor=on; do
  with 'with a tablet' "$display" "${tablet[@]}"
  click
  away
  over
done
with 'the window, made larger' gtk "${tablet[@]}"
keys ctrl+alt+plus
keys ctrl+alt+plus
keys ctrl+alt+0
keys ctrl+alt+f
click
keys ctrl+alt+f
keys ctrl+alt+minus
over
with 'zoom-to-fit from the start' gtk,zoom-to-fit=on "${tablet[@]}"
xdotool windowsize "$window" 1800 1100
sleep 1.5
look 'after a person made it larger'
over
with 'full screen from the start' gtk,full-screen=on,zoom-to-fit=on "${tablet[@]}"
over
exit 0
