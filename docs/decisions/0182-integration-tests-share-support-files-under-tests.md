# 0182. The integration tests share their scaffolding as files under `tests/support/`

Date: 2026-12-22
Status: accepted

## Context

The app's integration tests each had their own scratch directory type and their own loop
that clears a child's environment but for PATH and the coverage variables. Record 0008 says
further test support for the integration tests goes behind `ccworld-term`'s `testutil`
feature. The command set-up names the app's binary and the variables its coverage run needs,
which the terminal crate has no business knowing.

## Decision

Scaffolding that knows nothing of the app's or the terminal's types lives in
`crates/ccworld/tests/support/`, one file per thing, and a test includes what it uses with
`#[path]`. Support that models the terminal's output stays behind `testutil`, as 0008 says.

## Alternatives

- **The `testutil` feature of `ccworld-term`.** Its `TempDir` would fit the directory, but the
  command set-up would still need a home, and the type would have to be rewritten without
  `unwrap` to be compiled outside tests.
- **One `support/mod.rs`.** A test binary that used only part of it would fail the lint on
  unused code.

## Consequences

A new integration test starts from one or two `#[path]` lines. Each binary compiles its own
copy. Revisit if a second crate's tests need the same files.
