#!/usr/bin/env bash
# The last commit of `main` whose run of this workflow passed, for `merge-rule.sh` (TASKS item
# 229). A push is compared with it and not with the push before: a run that failed, or that a newer
# push replaced while it waited, is never the last that passed, so its code stays in the comparison
# and is tested by the next run. Runs on `main` go one at a time, so the one before has ended.
#
# On a pull request there is nothing to look up. If the lookup fails, the answer is empty, and the
# change is then judged as code. Reads EVENT and GH_TOKEN.
set -euo pipefail

commit=
if [[ $EVENT == push ]]; then
  commit=$(gh run list --repo "$GITHUB_REPOSITORY" --workflow ci.yml --branch main --event push \
    --status success --limit 1 --json headSha --jq '.[0].headSha // ""') || commit=
  echo "The last commit of main whose run passed: ${commit:-not found}"
fi
echo "commit=$commit" >> "$GITHUB_OUTPUT"
