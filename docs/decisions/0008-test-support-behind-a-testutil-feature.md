# 0008. Test support the app's integration tests need sits behind a `testutil` feature

Date: 2026-12-03
Status: accepted

## Context

The scenario tests (`crates/ccworld/tests/scenarios.rs`) run a hook payload through the real
app and read what the terminal would show. To read it they need a model of the screen that
understands ccworld's own output: the frame diff's sequences, `tty::ENTER` and `tty::LEAVE`,
and OSC 99 notices. That model lived inside the diff's unit tests. An integration test is a
separate crate, so it cannot see anything behind `#[cfg(test)]` in `ccworld-term`. The
dependency tree has no external crate, and the release binary must not carry test code.

## Decision

`ccworld_term::testutil` is compiled under `#[cfg(any(test, feature = "testutil"))]`.
`crates/term/Cargo.toml` declares `testutil = []`, off by default, and `crates/ccworld/Cargo.toml`
turns it on only in `[dev-dependencies]`. The module holds `Screen`, a strict model: any
sequence it does not know fails the test, so it also guards the output vocabulary. `TempDir`
in the same module stays `#[cfg(test)]`, because only the crate's own tests use it.

Code behind the feature is not test code to the compiler, so it keeps every lint of the bar:
the model reports what it rejects as `Err` from `try_play`, and `play` turns that into one
assertion.

## Alternatives

- **A separate test-support crate.** One more workspace member to build and lint, and the
  model needs `Style` and `Notification`, so it would depend on `ccworld-term` anyway.
- **A copy of the model in `tests/`.** Two models of one output drift apart, and the diff's
  own tests would no longer check the model the scenarios trust.
- **Making the model public unconditionally.** It would ship in every build of the crate.

## Consequences

With resolver 3, dev-dependency features are not unified into normal builds, so `cargo build
--release` leaves the model out, while `--all-features` checks (lint, docs, coverage, mutation
testing) compile, lint and test it. Another piece of test support the integration tests need
goes behind the same feature, not a new one. Revisit if a second crate needs test support of
its own.
