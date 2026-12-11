# 0103. One table of budgets, and a bench that judges its figures

Date: 2026-12-10
Status: accepted
Supersedes in part 0093: a figure equal to an "under" budget is over, not met.

## Context

The budgets lived in the prose of CONSTRAINTS.md, in four constants of the profile report and
in test assertions. `ccworld bench` printed numbers and never failed.

## Decision

- `bench::budget` is the one table of budgets in source: key, limit, unit, whether a value at
  the limit passes ("at most") or not ("under"), and the words of CONSTRAINTS.md.
- A measurement is a section, a function from the number of frames to the report it prints and
  the figures it returns, registered in the list in `bench::figure`. The live bench needs a
  directory and a profiler, so the command runs it beside that list.
- `bench --check` adds a line per figure, `ok`, `over` or `recorded`, then one per budget
  without a figure, `not measured`, and exits 1 on any `over`. A time is the smallest of 3
  runs; everything else is the first run's. The further live runs last 1 s, as the one time
  taken from them is to the first frame.

## Alternatives

- **Budgets read from CONSTRAINTS.md.** The binary would parse prose; a test holds the table's
  words to the file instead.
- **Judging in tests.** Tests run unoptimised and under load, so a time budget cannot be held
  there.

## Consequences

A new measurement is a module and one line. A budget with no measurement does not fail the
check, so it can pass while measuring less than everything.
