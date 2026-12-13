#!/usr/bin/env bash
# The mutants-plan job: writes shards=<list> to GITHUB_OUTPUT, the runners the change's mutants are
# tested on. Fails when the plan cannot be made. Reads BASE_REF, PR_HEAD and BEFORE
# (scripts/ci-base.sh) and GITHUB_OUTPUT.
set -e
# Assigned on a line of its own: a failure inside echo's argument would not fail the step.
shards="$(node scripts/mutation-gate.mjs --plan --base "$(scripts/ci-base.sh)")"
echo "shards=$shards" >> "$GITHUB_OUTPUT"
