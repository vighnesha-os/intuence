#!/usr/bin/env bash
# Runs the merge rule (TASKS item 229; `cargo xtask merge-rule`): `kind`, whether the change is
# documents only, or `verdict`, what every job's result says. It only finds the commits and the
# judge; the rule is developer-tools/xtask/src/merge_rule.rs.
#
# Reads EVENT, INTO (the branch the change goes to) and HEAD (its last commit); on a push,
# LAST_PASSED (last-passed.sh); for `verdict`, NEEDS.
set -euo pipefail

judge=$PWD
base=
case $EVENT in
  pull_request)
    # The checkout is the merge commit GitHub made: its first parent is the tip of the branch
    # merged into, and its second the pull request's head. The judge is built from that tip, so
    # a change to the rule does not judge itself.
    tip=$(git rev-parse --verify 'HEAD^1')
    if git cat-file -e "$tip:developer-tools/xtask/src/merge_rule.rs" 2>/dev/null; then
      judge=$RUNNER_TEMP/judge
      git worktree add --quiet --detach "$judge" "$tip"
      echo "The judge is built from $INTO's tip, $tip."
      if [[ $(git rev-parse --verify --quiet 'HEAD^2') == "$HEAD" ]]; then
        base=$tip
      else
        echo "The checkout does not merge $HEAD: the change is judged as code."
      fi
    else
      echo "$INTO has no merge rule yet: this change's own judge runs, and may only answer \"code\"."
    fi
    ;;
  push)
    base=$LAST_PASSED
    ;;
esac

cd "$judge"
bash .github/ci/install-rust.sh
case $1 in
  kind)
    cargo --locked xtask merge-rule kind "$EVENT" "$INTO" "$base" "$HEAD" | tee -a "$GITHUB_OUTPUT"
    ;;
  verdict)
    cargo --locked xtask merge-rule verdict "$EVENT" "$INTO" "$base" "$HEAD"
    ;;
esac
