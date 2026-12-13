#!/usr/bin/env bash
# The bar-review job: writes what the floor guard says about the bar to the job summary and sets or
# removes the pull request's bar-change label. It never fails for what it finds or cannot find out.
# Reads BASE_REF and PR_HEAD (scripts/ci-base.sh), PR, GH_TOKEN, RUNNER_TEMP, GITHUB_REPOSITORY and
# GITHUB_STEP_SUMMARY.
set -e
guard=0
node scripts/floor-guard.mjs --base "$(scripts/ci-base.sh)" --report-bar-changes >"$RUNNER_TEMP/guard.log" 2>&1 || guard=$?
notice=0
node scripts/bar-notice.mjs <"$RUNNER_TEMP/guard.log" >"$RUNNER_TEMP/notice.md" || notice=$?
if [ "$guard" -eq 2 ]; then notice=3; fi
case "$notice" in
  0) cat "$RUNNER_TEMP/notice.md" >> "$GITHUB_STEP_SUMMARY" ;;
  10) echo "The bar did not change." >> "$GITHUB_STEP_SUMMARY" ;;
  *)
    {
      echo "## Bar change unknown"
      echo
      echo "The floor guard could not run (guard exit $guard, report check exit $notice), so the bar is treated as changed."
    } >> "$GITHUB_STEP_SUMMARY"
    ;;
esac
if [ "$notice" -eq 10 ]; then
  gh pr edit "$PR" --remove-label bar-change --repo "$GITHUB_REPOSITORY" || true
else
  # A fork's token is read-only, so labelling is best effort.
  gh label create bar-change --color d93f0b --description "Changes the quality bar" --repo "$GITHUB_REPOSITORY" || true
  gh pr edit "$PR" --add-label bar-change --repo "$GITHUB_REPOSITORY" || true
fi
