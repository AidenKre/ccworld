# 0001. The quality bar is enforced by checks, in three stages, with the owner alone able to loosen it

Date: 2026-12-03
Status: accepted

## Context

Most of ccworld is written by agents, in volumes nobody reads line by line. An agent that
meets a failing check takes the cheapest road to a passing one: it silences the lint, skips
the test, or lowers the number. The agent also writes the tests, so a suite that passes
proves little by itself.

## Decision

The bar is written in `CONSTRAINTS.md` and enforced by commands, grouped into three stages
by cost: after every edit, before work is handed back, and in CI. A diff-scoped guard
(`scripts/floor-guard.mjs`) watches for the cheap roads. It separates code findings, which
the agent must fix, from changes to the bar itself, which only the repository owner can
approve.

## Alternatives

- **Review everything by hand.** It does not scale to the volume, and it is the thing this
  replaces.
- **Run every check everywhere.** Slow checks in the edit loop get switched off, which is
  worse than not having them.
- **Make a change to the bar fail the required CI check.** With `main` protected, that would
  make an approved change impossible to merge. So the strict guard runs as its own job,
  `bar-review`, which fails visibly and is not required.
- **Rewrite the guard in Rust.** It would remove Node as a development requirement. It was
  kept in Node because it was adapted from an existing reference implementation, and it
  needs to work before the Rust code it guards compiles.

## Consequences

- An agent cannot reach a green build by weakening a check without leaving a red mark that
  the owner sees.
- At least three checks are opinions from outside the project and cannot be satisfied by
  code that merely agrees with itself: the RustSec advisory database, gitleaks' rules, and
  mutation testing.
- The guard reads diffs with regular expressions. It catches the moves agents make, not a
  determined person hiding a change. If its false positives start costing more than they
  save, replace it with a real tool instead of loosening its patterns.
- Development needs Node and five command-line tools beyond the Rust toolchain.
