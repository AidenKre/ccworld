# 0138. The macOS test job turns nextest's double spawn off

Date: 2026-12-12
Status: accepted

## Context

Every test pays a process floor on macOS: the median of 475 trivial tests was 21 to 28 ms in
three `test-macos` logs, against 4 to 8 ms on Linux. nextest starts each test as two execs: a
hidden `cargo-nextest __double-spawn`, which then execs the test binary.

What that protects, read in the source at tag `cargo-nextest-0.9.152`, the version CI installs:

- `nextest-runner/src/double_spawn.rs` does one thing. It blocks SIGTSTP around the spawn and
  unblocks it in the copy, closing a race in which a Ctrl-Z during a spawn leaves the runner
  stuck (also `site/src/docs/design/architecture/signal-handling.md`).
- It is not what keeps tests from sharing descriptors. On Apple a concurrent spawn could inherit
  another test's capture pipe; `nextest-runner/src/test_command.rs` stops that with
  `PROCESS_SPAWN_LOCK` around pipe creation and spawning, on both paths. A direct spawn and one
  through the copy take the same lock: both programs are absolute paths.
- Each test keeps its own process, process group, capture pipes and null standard input.
- `cargo-nextest/src/dispatch/core/base.rs` turns it off when `NEXTEST_DOUBLE_SPAWN` is `0`.

## Decision

The `test-macos` job sets `NEXTEST_DOUBLE_SPAWN=0`. Nothing else does.

The race needs a SIGTSTP to reach the runner. A CI job has no terminal, and no test of ours
sends a signal to anything but a child it started.

## Alternatives

- Setting it in the Makefile: `make test` at a terminal could then hang on Ctrl-Z.
- Turning it off on Linux too: the floor there is small, an estimated second a coverage part.

## Consequences

The same tests run and none can pass or fail differently. The saving is estimated at 5 to 15 s
of the macOS job and is not yet measured; if the median time of the trivial tests does not move,
the floor is the machine's cost of an exec, and this setting should be removed.

A test that signals its whole process group or its parent, or a self-hosted runner driven from
a terminal, would be a reason to look again. So is a new nextest version that gives the double
spawn a second job: read `double_spawn.rs` when the version moves.
