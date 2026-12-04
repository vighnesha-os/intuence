#!/usr/bin/env bash
# For the branch ci-control/t253 alone: starts the package as a double-click does, with QEMU's window,
# on the runner's own desktop, and closes that window when the record has its last line. It says how
# large the screen and the window are. No picture is taken, and nothing leaves the job.
set -euo pipefail

here=$(cygpath -m "$GITHUB_WORKSPACE")/.github/ci

qemu='/c/Program Files/qemu/qemu-system-x86_64.exe'
echo "--- this QEMU's windows, and its firmware for x86-64"
"$qemu" -display help
ls "/c/Program Files/qemu/share" | grep -i edk2 || true

windows() {
  powershell -NoProfile -ExecutionPolicy Bypass -File "$here/control-t253-window.ps1" "$@"
}

# How large each of QEMU's windows opens, on a small screen and on a larger one, and what the keys
# do that START-HERE.txt names. The firmware alone runs in it, and its picture is 1280 by 800 too.
for screen in "1024 768" "1920 1080"; do
  powershell -NoProfile -Command "Set-DisplayResolution -Width ${screen% *} -Height ${screen#* } -Force" || true
  for display in sdl gtk; do
    echo "--- -display $display"
    "$qemu" -machine q35,i8042=off -m 256M -nodefaults -vga std -display "$display" \
      -drive "if=pflash,format=raw,readonly=on,file=C:/Program Files/qemu/share/edk2-x86_64-code.fd" \
      < /dev/null &
    sleep 10
    windows || true
    windows press || true
    windows press || true
    taskkill //F //IM qemu-system-x86_64.exe > /dev/null || true
    wait $! || true
  done
done

zip=$(ls "$(cygpath -u "$GITHUB_WORKSPACE")"/target/package/*.zip)
place=$(cygpath -u "$RUNNER_TEMP")/window
mkdir "$place"
cd "$place"
unzip -q "$zip"
cd ./*/
cmd //c start.cmd < /dev/null > ../said.txt 2>&1 &
start=$!

last=$(sed -n 's/.*findstr.exe" \/l \/c:"\([^"]*\)".*/\1/p' start.cmd | sed -n 1p)
for second in $(seq 600); do
  kill -0 $start 2>/dev/null || break
  if [ "$second" = 20 ]; then windows || true; fi
  if [ "$second" = 25 ]; then windows press || true; fi
  grep -qF "$last" arnava-log.txt 2>/dev/null && break
  sleep 1
done
echo "--- after $second s"
windows || true
echo "--- the window is asked to close"
taskkill //IM qemu-system-x86_64.exe || true
for _ in $(seq 60); do
  kill -0 $start 2>/dev/null || break
  sleep 1
done
code=0
if kill -0 $start 2>/dev/null; then
  echo "it did not close"
  taskkill //F //IM qemu-system-x86_64.exe || true
  code=1
fi
wait $start || code=$?
echo "--- the start file (exit code $code)"
cat ../said.txt
echo "--- QEMU"
cat run/qemu-said.txt || true
echo "--- the end of the record"
tail -n 5 arnava-log.txt || true
grep -q 'started, checked itself and finished' ../said.txt && [ $code = 0 ]

# In run 47263420161 a start just after one that was ended by force was refused. So this ends and
# starts it some times more.
cd "$(cygpath -u "$GITHUB_WORKSPACE")"
for again in 1 2 3; do
  echo "--- package-test again, $again of 3"
  cargo --locked xtask package-test > ../again.txt 2>&1 || { cat ../again.txt; exit 1; }
  grep 'xtask: package-test' ../again.txt
done
