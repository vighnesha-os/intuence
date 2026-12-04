#!/usr/bin/env bash
# For the branch ci-control/t253 alone: starts the package again, as many times as it is told, and
# prints what the start file said and the whole record. `package-test` ends a start at the first
# line that must not be there, and this one goes on, so it shows which later checks fail too. It
# judges nothing. Nothing leaves the job but its log.
set -euo pipefail

zip=$(ls "$GITHUB_WORKSPACE"/target/package/*.zip)
for start in $(seq "$1"); do
  place=$RUNNER_TEMP/record-$start
  mkdir "$place"
  unzip -q "$zip" -d "$place"
  cd "$place"/*/
  echo "--- start $start of $1, $(date -u +%H:%M:%S) UTC, load $(uptime | sed 's/.*averages*: //')"
  sh start.sh --headless > ../said.txt 2>&1 < /dev/null &
  pid=$!
  second=0
  while kill -0 $pid 2> /dev/null && [ $second -lt 300 ]; do
    sleep 1
    second=$((second + 1))
  done
  # The kernel stays as it is after a check that it does not go on without.
  kill -TERM $pid 2> /dev/null && echo "it had not ended after $second s, and was stopped"
  code=0
  wait $pid || code=$?
  echo "it ended after $second s, with exit code $code"
  cat ../said.txt
  echo "--- of its record: the timer, and what failed"
  grep -aE 'APIC timer|late under|boot refused|panic|boot verdict|failed$|is wrong' arnava-log.txt || true
  echo "::group::the whole record of start $start"
  cat arnava-log.txt || true
  echo "::endgroup::"
done
