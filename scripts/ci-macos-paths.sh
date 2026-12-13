#!/usr/bin/env bash
# Writes macos=true or macos=false to GITHUB_OUTPUT: whether this run needs the macOS tests. Only a
# pull request can do without them, where scripts/needs-macos.mjs says its diff does not reach
# them. Reads GITHUB_EVENT_NAME, BASE_REF and PR_HEAD (scripts/ci-base.sh), RUNNER_TEMP and
# GITHUB_OUTPUT.
set -e
macos=true
if [ "$GITHUB_EVENT_NAME" = pull_request ]; then
  # An unlistable diff is an empty list, which needs-macos reads as "run the tests".
  git diff --name-only --no-renames -z "$(scripts/ci-base.sh)...HEAD" >"$RUNNER_TEMP/paths.txt" || : >"$RUNNER_TEMP/paths.txt"
  status=0
  node scripts/needs-macos.mjs <"$RUNNER_TEMP/paths.txt" || status=$?
  if [ "$status" -eq 10 ]; then macos=false; fi
fi
echo "macos=$macos" >> "$GITHUB_OUTPUT"
