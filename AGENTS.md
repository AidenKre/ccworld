# Working in this repository

Read CONSTRAINTS.md before writing code. Do not weaken it to make a change pass.

## Checks

- Run `make check-fast` after edits and `make check-task` before handing work back.
  `make check-full` runs in CI on every pull request and must pass there before the
  merge; run it locally only where no CI will. Work is not finished while
  `make check-task` or CI's `check-full` fails.
- Push to a pull request only after `make pre-push` passes: it runs `make check-task`, then
  mutation testing of your diff alone (niced, two jobs), so the first push is green in CI.
  Batch all fixes into one push.
- When a check fails, fix the code. If you think the rule is wrong for this case, stop and
  say so. Do not add a suppression, skip or delete a test, edit a threshold, change a
  checker's configuration or add an exception row yourself.

## Shell commands

- Combine related read-only checks (`git status`, `git diff`, `git log`, `grep`) into one
  command, or send them as parallel tool calls: every separate call re-reads the whole session.
- Run the usual check sequence with `sh scripts/check-quiet.sh`. It runs the steps of
  `make check-task` in order, prints nothing for a step that passes and one line at the end, and
  on a failure prints `FAILED: <step>` and the last 40 lines of that step's output.

## Tests

- Write the test with the change. Changed lines need 80% coverage, and 80% of the ways
  `cargo-mutants` can break them must be caught, so a test has to assert on results, not
  just run the code.
- A bug fix starts with a test that fails because of the bug.
- Tests run with an empty home directory and no terminal. Build what a test needs inside a
  temporary directory and pass paths in; never read the real home directory or a live
  terminal.
- Never copy real session files, transcripts or paths from your own machine into the
  repository. It is public. Write fixtures by hand.

## Comments

- Every module starts with a `//!` comment saying what it is for and what it must not know
  about. Every item another module can see has a `///` comment saying what it promises.
- Inside a function, comment only the why: a constraint, a measured number, the cause of a
  workaround. If the comment restates the line below it, delete the comment.
- No history ("now uses", "changed to", "fixed"): that belongs in the commit message. No
  commented-out code.

## Dependencies

- Reach for the standard library first. A new dependency is reported to the owner for
  approval, so say in the commit message what it is for and what was considered instead.

## Commits and pull requests

- `main` is protected. Work on a branch and open a pull request. The coordinating agent merges
  it once its required checks pass; the owner does not merge by hand.
- A `test-macos` job that ran and failed always blocks the merge. GitHub often never gives it a
  runner, and then cancels it with zero steps: that does not block if the whole suite
  (`make test`) passed on the owner's Mac at the exact commit being merged, and the pull request
  names the commit, the command and the result (docs/decisions/0194).
- One logical change per commit and per pull request. The subject line is an imperative
  sentence of at most 72 characters; the body says why the change was needed.
- A change to the quality bar (CONSTRAINTS.md, a checker's configuration, a new dependency)
  goes in its own commit.

## Decisions

- A choice that constrains future code (a module boundary, a file format, a protocol, a
  dependency chosen over another) gets a short record in `docs/decisions/`. See the README
  there.
