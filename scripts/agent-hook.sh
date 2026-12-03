#!/bin/sh
# Runs one stage of the checks for an agent harness hook (see .claude/settings.json).
#
#   scripts/agent-hook.sh fast   after an edit: floor guard and format
#   scripts/agent-hook.sh task   when the agent stops: everything in `make check-task`
#
# Exit 0: passed, or nothing to check.
# Exit 2: a check failed. The harness hands the output back to the agent, and at the task
#         stage keeps it working instead of letting it stop.
#
# Two cases are reported to the person instead of being pushed back at the agent, because
# the agent cannot resolve them: a missing tool (it cannot install one; CI is where that
# fails hard), and a change to the quality bar itself (only the owner can approve one; CI
# marks it with a failed bar-review job).

stage=${1:-fast}
input=$(cat)

root=$(git rev-parse --show-toplevel 2>/dev/null) || exit 0
cd "$root" || exit 0
PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

# Shown to the person by the harness. The text must be safe inside a JSON string.
say() { printf '{"systemMessage":"%s"}\n' "$1"; }

case $stage in
  fast) tools="make node cargo" ;;
  task) tools="make node cargo cargo-llvm-cov diff-cover gitleaks" ;;
  *)
    echo "agent-hook: unknown stage '$stage'" >&2
    exit 2
    ;;
esac
missing=
for tool in $tools; do
  command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if [ -n "$missing" ]; then
  say "ccworld checks did NOT run: missing$missing. See Running the checks in CONSTRAINTS.md."
  exit 0
fi

stamp=target/.check-task-passed
key=
if [ "$stage" = task ]; then
  # Nothing differs from the base: nothing to check.
  if git diff --quiet origin/main -- 2>/dev/null && [ -z "$(git ls-files --others --exclude-standard)" ]; then
    exit 0
  fi
  # This exact tree already passed: do not run the suite again.
  key=$({
    git rev-parse HEAD
    git diff HEAD
    git ls-files --others --exclude-standard -z | xargs -0 cat 2>/dev/null
  } | git hash-object --stdin)
  if [ -f "$stamp" ] && [ "$(cat "$stamp")" = "$key" ]; then
    exit 0
  fi
fi

log=$(mktemp)
trap 'rm -f "$log"' EXIT

if make "check-$stage" GUARD_FLAGS=--report-bar-changes >"$log" 2>&1; then
  if [ "$stage" = task ]; then
    mkdir -p target && printf '%s' "$key" >"$stamp"
    if grep -q 'floor-guard: BAR CHANGED' "$log"; then
      say "ccworld: this working tree changes the quality bar itself. Run 'make guard' to see what. In CI it shows as a failed bar-review job, for you to approve or reject."
    fi
  fi
  exit 0
fi

# The agent was already sent back once and it still fails: tell the person, and let it stop.
case $input in
  *'"stop_hook_active":true'* | *'"stop_hook_active": true'*)
    say "ccworld: make check-task still fails after the agent was sent back to fix it. Run it to see why."
    exit 0
    ;;
esac

{
  echo "make check-$stage failed. Fix the code. Do not weaken the check; see CONSTRAINTS.md."
  echo
  tail -n 60 "$log"
} >&2
exit 2
