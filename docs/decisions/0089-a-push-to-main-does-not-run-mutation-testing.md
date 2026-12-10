# 0089. A push to main does not run mutation testing

Date: 2026-12-10
Status: accepted

## Context
Every pull request mutation-tests its own change. The push to `main` after the merge tested
the same change again: the last such run took 21 runner-hours and all 20 job slots, so the
next pull request waited behind it.

## Decision
On a `push` event the `mutants-plan` and `mutants` jobs do not run, and `check-full` passes
only if `full-checks` passed. `full-checks` and `test-macos` still run on a push. On pull
requests and on the weekly run nothing changes: `check-full` fails unless the plan, every
shard and `full-checks` succeeded.

## Alternatives
- Mutation-test the push with fewer shards: still hours of runner time for a result the pull
  request already gave.
- Cancel the push run when a pull request is waiting: the outcome would depend on timing.

## Consequences
A branch that was behind `main` when it merged is not mutation-tested as merged, because its
pull request tested it against the older base. The whole test suite and coverage still run on
the merged result. Revisit if a merged change is found to have lost its mutation score this
way.
