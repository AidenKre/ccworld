## What changed and why

<!-- One logical change. Say why it was needed, and name any new dependency. -->

Closes #<issue>

## Floor guard

<!-- Paste the output of `node scripts/floor-guard.mjs --base origin/main --report-bar-changes`.
A bar change waits for the owner's `owner-approved` label. No agent adds that label. -->

## Merge criteria

- [ ] `make pre-push` passed locally before the first push (it runs `make check-task`, then mutation testing of the diff, niced, two jobs).
- [ ] CI `check-full` and `test-macos` are green on the pull request; changed lines are at least 80% covered and at least 80% of mutants in them are caught.
- [ ] One pull request from branch `keeper/<issue>-<slug>`, body contains `Closes #<issue>`; commit subjects are imperative, at most 72 characters, and the body says why.
- [ ] No new suppression, skipped or deleted test, edited threshold, changed checker configuration or exception row. A new dependency is named in the commit message with what was considered instead.
- [ ] Every new module starts with a `//!` comment (what it is for, what it must not know about) and every item another module can see has a `///` comment.
- [ ] No real session data, user paths, names or transcripts anywhere in code, fixtures, records or comments (the repository is public).
- [ ] If something here cannot be met, the agent stops and comments on the issue; it does not weaken a check.
