#!/bin/sh
# Runs the steps of `make check-task`, in its order, for an agent session. A step that passes prints
# nothing; the end prints one line with the step count. The first step that fails prints
# `FAILED: <step>` and the last 40 lines of its output, and stops the run with status 1. This saves
# the tokens a session spends reading the output of checks that passed.
# It must not know what a step does (that stays in the Makefile) and reads nothing outside the
# repository.
set -u

# Steps of `make check-task`, with `check-fast` (guard, fmt) written out.
steps="guard fmt lint docs test-changed secrets"

cd "$(dirname "$0")/.." || exit 1

# Output is kept in files, not pipes, so a step's exit status is the one make returned.
dir=$(mktemp -d "${TMPDIR:-/tmp}/check-quiet.XXXXXX") || exit 1
trap 'rm -rf "$dir"' EXIT
# A trapped signal ends the script through the EXIT trap, so the directory goes on interrupt too.
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

count=0
for step in $steps; do
  if ! make "$step" >"$dir/$step.log" 2>&1; then
    echo "FAILED: $step"
    tail -n 40 "$dir/$step.log"
    exit 1
  fi
  count=$((count + 1))
done
echo "check-quiet: $count steps ok"
