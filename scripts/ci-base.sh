#!/bin/sh
# Prints the commit a CI run should compare against.
#
# A pull request run checks out GitHub's merge commit of the pull request's head (PR_HEAD) into
# its target branch, and that commit is the same in every job of the run. Its first parent is
# the target commit it was merged with, so that is the base: origin/<target> is fetched by each
# job at its own time, and when the target moves during a run (a stacked parent merging) the
# merge base, and so the diff, would differ between jobs. When HEAD is not that merge commit,
# a pull request is compared with its target branch (BASE_REF) as fetched.
#
# A push is compared with the commit the branch pointed at before (BEFORE), so a push straight
# to main is still checked against what was there. A scheduled run, or a first push with nothing
# before it, falls back to origin/main, where the difference is empty.
if [ -n "${BASE_REF:-}" ]; then
  second="$(git rev-parse -q --verify 'HEAD^2^{commit}' 2>/dev/null)"
  first="$(git rev-parse -q --verify 'HEAD^1^{commit}' 2>/dev/null)"
  if [ -n "${PR_HEAD:-}" ] && [ "$second" = "$PR_HEAD" ] && [ -n "$first" ]; then
    echo "$first"
  else
    echo "origin/$BASE_REF"
  fi
elif [ -n "${BEFORE:-}" ] && git cat-file -e "${BEFORE}^{commit}" 2>/dev/null; then
  echo "$BEFORE"
else
  echo "origin/main"
fi
