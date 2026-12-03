#!/bin/sh
# Prints the commit a CI run should compare against.
#
# A pull request is compared with its target branch (BASE_REF). A push is compared with the
# commit the branch pointed at before (BEFORE), so a push straight to main is still checked
# against what was there. A scheduled run, or a first push with nothing before it, falls
# back to origin/main, where the difference is empty.
if [ -n "${BASE_REF:-}" ]; then
  echo "origin/$BASE_REF"
elif [ -n "${BEFORE:-}" ] && git cat-file -e "${BEFORE}^{commit}" 2>/dev/null; then
  echo "$BEFORE"
else
  echo "origin/main"
fi
