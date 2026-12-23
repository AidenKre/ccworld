# 0181. The modules of ccworld are layered, and a table holds their imports

Date: 2026-12-22
Status: accepted

## Context
Nineteen top-level modules of the `ccworld` crate imported each other in one cycle, so no layer
below the UI could be read, tested or split off alone. The boundary test matched text patterns
and checked one direction only (the model never names the UI).

## Decision
`crates/ccworld/tests/architecture/layers.rs` lists, for every top-level module, exactly the
modules its non-test code imports. An import not listed fails the test, and so does an entry
nothing uses. A new edge is turned round where it can be; the table changes only when the layers
should.

From the bottom up, the order to keep is: `sys`, `clock`, `paths`, `text` and the other leaves;
what reads and writes files (`claude`, `events`, `jsonl`, `debug`, `tokens`); the `model`; what
acts on it (`app`, `ui`, `hook`, `setup`, `status` and the keeper modules); then `commands`,
`bench` and `gallery`. Shared code goes below both of its users, and what a lower module needs
from a higher one is passed in.

Two knots are still in the table:

- `claude`, `debug`, `events`, `jsonl` and `tokens`. `debug` reads its log lines back with
  `claude::compact::parse_settings`, and `claude::tokens_file` uses the types of `tokens`.
- `bench` and `profile`, which share the gauges and budgets (record 0139).

## Alternatives
A crate for each layer lets the compiler hold the order, but needs the knots gone first. A list
of forbidden pairs leaves every pair not yet thought of open. A test for no cycle at all cannot
pass while the two knots stand.

## Consequences
A new import between modules costs a line in the table, where review sees it. `use` through
`super::` as far as the crate root counts; a path built by a macro does not. Once the knots are
gone, a test that the table has no cycle can replace the list of them.
