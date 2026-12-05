# 0013. The per-tick rules live in `crates/ccworld/tests/rules`, shared by path

Date: 2026-12-04
Status: accepted

## Context

Eight rules must hold on every tick of every run: bytes the strict screen accepts, a blocked
session always shown as blocked, the views of a session agreeing, the HUD's text intact, a
notice once per event, changed cells within the budget, bounded memory, and the terminal given
back. The scenario stories need them now. The animation pins, the random generators
(`make hunt`) and the byte-stream checker for a pty run will need the same code, and no new crate
is allowed for it.

## Decision

The rules are one module, `crates/ccworld/tests/rules/mod.rs`, with a `Watch` that plays the
bytes of each tick on the strict `Screen` and returns `Ok` or one line `rule N: ...`. Another
test binary or an example includes it with `#[path = "..."] mod rules;`; it needs only
`ccworld`, `ccworld_term` with `testutil`, and what the caller tells it (`Tick`: the writes, what
the model says each session is, the app's sizes, and whether a one-shot event began). Rule 6 judges
only frames after the longest of the app's own event durations has passed (`flow::settle_ms`,
built from the constants in `world`), since the 10% budget is for ambient frames.

## Alternatives

- **A module in the library behind a feature.** It would ship test vocabulary in the app's
  crate and tie the rules to the app's types; the rules read only words and bytes.
- **A new test-support crate.** One more workspace member for a few hundred lines (see ADR 0008).

## Consequences

A caller that cannot say what the model holds passes `known: None`, which skips the rules that
compare the screen with the model. Changing what a rule means is a change to the bar and goes in
its own commit.
