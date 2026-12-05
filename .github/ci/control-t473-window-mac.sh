#!/usr/bin/env bash
# For the branch ci-control/t253 alone: `sh start.sh --full-screen` on a Mac's screen that is awake (owner item 473),
# and the two ways out that its text names. The package is the one this job built, and it is started three times, each
# time from a folder of its own and in a terminal of its own.
#
#   1. As it is, without the option: the size of its window, to compare with.
#   2. With --full-screen: its size against the screen's, the page in one picture, and after the last page Command and
#      Tab, and then Control and C in Terminal.
#   3. With --full-screen: after the last page the mouse at the very top until the buttons are back, and the red one.
#
# What each line has to be stands in this script, beside what is looked at. "WRONG" makes the job red. "NOT SHOWN" does
# not: a program's key or its mouse did nothing there, not between other programs either, so that part says nothing about
# the start file, and the machine is ended by Control and C in the start's own terminal. Each such line says what was
# tried. The last line has how many there were of each.
#
# It runs on GitHub's runners alone, and never on a person's Mac: it fills the screen, presses keys, moves the mouse and
# takes one picture of the screen, which control-t473-window.swift reads and deletes at once.
set -uo pipefail

right=0
wrong=0
open=0
expect() { # what is looked at, what it was, what it has to be (an extended regular expression for all of it)
  if [[ $2 =~ ^($3)$ ]]; then
    right=$((right + 1))
    echo "as expected: $1: $2"
  else
    wrong=$((wrong + 1))
    echo "WRONG: $1: $2 (it has to be: $3)"
  fi
}
not_shown() {
  open=$((open + 1))
  echo "NOT SHOWN: $1"
}
within() { # seconds, and what has to become true
  local left=$(($1 * 5))
  shift
  until "$@"; do
    left=$((left - 1))
    [ $left -gt 0 ] || return 1
    sleep 0.2
  done
}

swiftc -o "$RUNNER_TEMP/window" "$GITHUB_WORKSPACE/.github/ci/control-t473-window.swift" || exit 1
window() { "$RUNNER_TEMP/window" "$@" 2>&1; }
zip=$(ls "$GITHUB_WORKSPACE"/target/package/*.zip) || exit 1
# Its machine, and not the start file's questions to it before.
qemu_runs() { pgrep -f '^[^ ]*qemu-system-x86_64 .*-nodefaults' >/dev/null; }
qemu_gone() { ! qemu_runs; }

# A start from a new folder. Its terminal is made by `script`, as in the start file's own tests, so the start's input
# and output are a terminal whether Terminal shows it or not. What is typed into Terminal goes to it through the named
# pipe `keys`, and so does what this script sends as that terminal itself (`types`). What it says is in `said`.
place=
prepare() { # its name, and the start's options
  place=$RUNNER_TEMP/start-$1
  shift
  mkdir "$place" && unzip -q "$zip" -d "$place" && mkfifo "$place/keys" || exit 1
  exec 3<>"$place/keys"
  {
    echo '#!/bin/bash'
    printf 'export PATH=%q\ncd %q || exit 1\n' "$PATH" "$(echo "$place"/*/)"
    cat <<'START'
typed=
if [ -t 0 ]; then
  stty raw -echo
  cat </dev/tty >../keys &
  typed=$!
fi
# `script` takes no named pipe as its input.
exec 4< <(exec cat ../keys)
from=$!
START
    printf '/usr/bin/script -q /dev/null sh start.sh %s <&4 | tee ../said\n' "$*"
    cat <<'END'
echo "${PIPESTATUS[0]}" >../status
kill $from $typed 2>/dev/null
[ -z "$typed" ] || stty sane
END
  } >"$place/start.command"
  chmod +x "$place/start.command"
}
in_terminal() { open -a Terminal "$place/start.command"; }
in_its_own() {
  # With job control, so that the start does not begin with Control and C turned off, as a shell's background does.
  set -m
  "$place/start.command" </dev/null >/dev/null 2>&1 3<&- &
  set +m
}
types() { printf "$1" >&3; }
says() { grep -qF "$1" "$place/said" 2>/dev/null; }
said() { [ -s "$place/said" ]; }
ended() { [ -s "$place/status" ]; }
finished() { grep -qF "$last" "$place"/*/arnava-log.txt 2>/dev/null; }
in_front() { [ "$(window front)" = "$1" ]; }
shown() { # what the terminal of this start has
  echo "    the terminal said:"
  tr -d '\r' <"$place/said" | sed 's/^/    | /'
}

# Whether a result is there as after a closed window, with status 0 and nothing left.
told() {
  within 30 ended || echo "    it had not ended after 30 s"
  expect 'the status' "$(cat "$place/status" 2>/dev/null || echo none)" 0
  local result
  result=$(tr -d '\r' <"$place/said" | grep -A 1 -F 'started, checked itself and finished. Its result:' | tail -n 1)
  expect 'the result' "$result" '  [0-9]+ of [0-9]+ checks passed.*|  all [0-9]+ checks passed.*'
  expect 'the record is named' "$(says 'The full record is in arnava-log.txt, in this folder.' && echo yes || echo no)" yes
  nothing_left
}
nothing_left() {
  within 10 qemu_gone
  expect 'QEMU afterwards' "$(qemu_runs && echo 'still runs' || echo gone)" gone
  expect "the start's number afterwards" "$(ls "$place"/*/run/process >/dev/null 2>&1 && echo there || echo gone)" gone
}

echo "--- the screen: $(window whole) points, $(window pixels); $(window rights)"
expect 'the screen' "$(window screen)" 'awake and not locked'
usual=$(window usual)
filled=$(window filled)
whole=$(window whole)
echo "    a window as it is has $usual points here, and the page has $filled where it fills the screen"

echo "--- 1 of 3: sh start.sh"
prepare usual
last=$(sed -n "s/^finished() { recorded '\(.*\)'; }$/\1/p" "$place"/*/start.sh)
[ -n "$last" ] || { echo "the start file does not say what its record's last line is"; exit 1; }
in_its_own
within 60 qemu_runs || echo "    QEMU had not started after 60 s"
at=$(window settled)
expect 'the window' "$at" "$usual, a window, at .*"
types '\003'
within 30 ended || echo "    it had not ended after 30 s"
# The normal start says nothing at Control and C; TASKS item 253 has that for a later file.
expect 'the status after Control and C' "$(cat "$place/status" 2>/dev/null || echo none)" 130
nothing_left
shown

# Starts it in Terminal, fills the screen by Enter, and waits for the last page.
keys=no
full() { # its name
  prepare "$1" --full-screen
  in_terminal
  if ! within 30 said; then
    not_shown "a start in Terminal: not possible on this runner, where Terminal did not open it within 30 s. It goes on in a terminal without a window"
    keys=no
    in_its_own
  fi
  within 60 says 'To stop now, press Control+C.'
  expect 'it says how to leave, and waits' "$(says 'To stop now, press Control+C.' && echo yes || echo no)" yes
  sleep 2
  expect 'QEMU before Enter' "$(qemu_runs && echo runs || echo 'not started')" 'not started'
  echo "    in front while it waits: $(window front)"
  if [ $keys = yes ] && in_front Terminal; then
    window enter
    within 10 says 'QEMU: ' || not_shown "Enter in Terminal: not possible on this runner, where a program's Enter did not arrive within 10 s"
  fi
  says 'QEMU: ' || types '\n'
  within 60 qemu_runs || echo "    QEMU had not started after 60 s"
  at=$(window settled)
  expect 'the window, once it has settled' "$at" "$filled, in full screen, at .*|$whole, in full screen, at 0,0"
  expect 'in front now' "$(window front)" 'qemu-system-x86_64'
  within 180 finished
  expect 'the last page' "$(finished && echo 'the record has its last line' || echo 'it did not come within 180 s')" \
    'the record has its last line'
  sleep 5
}

# Whether Command and Tab, pressed by a program, do anything on this runner: between two programs that are not QEMU,
# before any start that fills the screen. If they do, what they do from a filled screen is the start's own matter.
echo "--- the keys: Command and Tab between Terminal and what was in front before"
before=$(window front)
open -a Terminal
if within 20 in_front Terminal; then
  sleep 2
  window switch
  sleep 2
  other=$(window front)
  window switch
  sleep 2
  echo "    in front: first $before, then Terminal, then $other, then $(window front)"
  if [ "$other" != Terminal ] && in_front Terminal; then keys=yes; fi
fi
[ $keys = yes ] || not_shown "Command and Tab: not possible on this runner, where a program's did nothing between two other programs"

echo "--- 2 of 3: sh start.sh --full-screen, and out by Command and Tab, and Control and C"
full keys
expect 'the window at the last page' "$(window settled)" \
  "$filled, in full screen, at .*|$whole, in full screen, at 0,0"
seen=$(window page)
echo "$seen" | sed 's/^/    /'
# Two points for the edges, which are drawn smaller than the machine drew them.
read -r wide by high <<<"$filled"
size=$(sed -n 's/^the page is \([0-9]* by [0-9]*\),.*/\1/p' <<<"$seen")
read -r w by h <<<"${size:-0 by 0}"
expect 'the page in the picture' \
  "$w by $h: $([ $((w - wide)) -ge -2 ] && [ $((w - wide)) -le 2 ] && [ $((h - high)) -ge -2 ] && [ $((h - high)) -le 2 ] && echo 'as large as the screen has room for' || echo 'another size')" \
  '.*: as large as the screen has room for'
# The last page's letters begin in the third of its 80 columns and end in the 77th at the most.
expect 'its letters' "$(sed -n 's/^its letters are //p' <<<"$seen")" \
  'from [1-5] to 9[0-7] % of its width, and from [0-9] to [7-9][0-9] % of its height'
echo "    in front before Command and Tab: $(window front)"
if [ $keys = yes ]; then
  window switch
  within 10 in_front Terminal
  sleep 2
  expect 'in front after Command and Tab' "$(window front)" Terminal
  if in_front Terminal; then
    window control-c
    within 20 ended
    expect 'Control and C, pressed in Terminal' "$(ended && echo 'ended the start' || echo 'did not end it')" 'ended the start'
  fi
else
  not_shown "Command and Tab out of a filled screen, and Control and C pressed in Terminal: not possible on this runner, as above"
fi
ended || {
  echo "    Control and C by the terminal itself"
  types '\003'
}
told
shown

# Whether a program's mouse at the very top brings the buttons back on this runner: in Terminal's own full screen. If it
# does, what it does over a filled screen is the start's own matter.
echo "--- the mouse: at the very top of Terminal's own full screen"
mouse=no
open -a Terminal
within 20 in_front Terminal
sleep 1
echo "    into full screen, $(window full)"
found=$(window top Terminal)
echo "$found" | sed 's/^/    /'
[[ $found != *'the buttons are back'* ]] || mouse=yes
echo "    and back, $(window back)"
[ $mouse = yes ] ||
  not_shown "the mouse at the very top: not possible on this runner, where a program's did not bring Terminal's buttons back"

echo "--- 3 of 3: sh start.sh --full-screen, and out by the red button"
full red
echo "    in front before the mouse moves: $(window front)"
found=$(window top qemu-system)
echo "$found" | sed 's/^/    /'
if [[ $found == *'the red button was clicked'* ]]; then
  asked=$(window question)
  echo "$asked" | sed 's/^/    /'
  expect 'after the red button' "$(tail -n 1 <<<"$asked")" "it asked nothing, and ended|'.*' was clicked"
  within 20 ended
  expect 'the red button' "$(ended && echo 'ended the start' || echo 'did not end it')" 'ended the start'
elif [ $mouse = yes ]; then
  expect 'the red button' "it did not come back, and Terminal's did" 'it came back'
else
  not_shown "the red button: a program's mouse brought back neither it nor Terminal's, and this run cannot say whether a person's would"
fi
ended || {
  echo "    Control and C by the terminal itself"
  types '\003'
}
told
shown

echo "--- $right lines as expected, $wrong WRONG, $open NOT SHOWN"
pkill -f '^[^ ]*qemu-system-x86_64 '
[ $wrong = 0 ]
