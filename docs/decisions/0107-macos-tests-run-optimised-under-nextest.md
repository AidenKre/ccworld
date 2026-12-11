# 0107. The macOS tests are built at opt-level 1 and run under nextest

Date: 2026-12-11
Status: accepted

## Context

Every check of a pull request should finish within 15 minutes of the push. `test-macos`
took 10 to 18.5 minutes. In runs 48721848456 and 48720773451 the build took 25 to 60 s and
the rest was tests, built unoptimised and run by `cargo test` one binary after another:
the lib binary alone took 355 and 483 s.

The mutation gate's baseline runs the same suite at opt-level 1 on Linux in 71 to 86 s,
and 0087 measured the slowest test at 1.3 s instead of 13 s. Neither is a macOS figure.

## Decision

The `test-macos` job sets `CARGO_PROFILE_DEV_OPT_LEVEL=1` and line tables for debug
information. `make test` runs `cargo nextest run`, then `cargo test --doc`. The same tests
run, with debug assertions and overflow checks on.

## Alternatives

- Splitting the job across macOS runners: they are the scarcest, and each part would
  build again.
- Setting the profile in the Makefile: rust-cache would not see it, and would restore a
  cache of unoptimised dependencies that every run then rebuilds and never saves.

## Consequences

`make test` needs `cargo-nextest`, as `make coverage` does. No CI run on macOS tests an
unoptimised build. A test that relies on another test's state in the same process would
fail.
