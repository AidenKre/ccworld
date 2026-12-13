# 0131. A mutant's tests run the importers of a file without tests first

Date: 2026-12-12
Status: accepted; adds to 0113

## Context
`gallery/sheet_sources.rs` has no tests of its own, and the one test that reads it is in
`gallery::sheets`, which 0113 orders by name among the gallery tests. In the two shard runs of the
one pull request of eleven that changed it, 22 of its 50 caught mutants were caught only after
30% or more of the suite had run, at 55% for the median caught mutant.

## Decision
Where a changed file has no test of its own, the modules that import it run first after the
picture tests (priority 95). A module that holds the file gives only its `tests`. Imports are read
from `use` statements in the same crate.

## Alternatives
- Which test ran which line, from a coverage run: exact, but a second build and run to keep
  current, for one known case.
- A list of pairs kept by hand: goes stale without saying so.

## Consequences
Only the order changes. A file without tests that many modules import lifts all of them ahead of
the changed modules. Replaying the measured runs, the slowest shard of that pull request would
have been 73 to 74 s shorter.
