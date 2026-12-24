# 0194. A macOS job that got no runner does not block a merge

Date: 2026-12-24
Status: accepted

## Context
GitHub often never gives `test-macos` a runner. The job is then cancelled with zero steps, so it
says nothing about the change, and a required check that never runs holds the pull request.

## Decision
A `test-macos` that ran and failed always blocks the merge. One that got no runner does not, if
the whole suite (`make test`, what the job runs) passed on the owner's Mac at the exact commit
being merged and the pull request names the commit, the command and the result. The owner
approved this on 2026-12-24.

## Alternatives
- Wait and run the job again: a pull request stays held for as long as GitHub has no macOS runner.
- Drop the job: main and pull requests would lose the run on a second machine.

## Consequences
A merge can rest on one Mac, the owner's, whose state CI does not control: a failure that shows
only on a fresh runner appears first on main. Whoever merges has to tell "got no runner" from
"failed" by the job's steps. Revisit if macOS runners become dependable.
