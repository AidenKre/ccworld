# 0113. A mutant's tests run the changed modules first

Date: 2026-12-11
Status: accepted; adds to 0087

## Context

In run 48760646610 (487 mutants run, 15 shards) the 433 caught mutants took 37.5 s of test each
on average (median 41 s), against 17 s of build. nextest runs tests in name order, so a break in
`world`, the last module, was found only after most of the suite had run.

The suite is bound by processor time, not by its longest test: on a four-vCPU runner (two cores)
it took 86 s and 303 processor-seconds, and two copies at once took 163 s each, whatever the
number of test threads (run 48767508808).

## Decision

The mutation gate writes a nextest tool configuration that runs first the picture test of each
gallery entry whose pin file the change moved (priority 100), then the tests of each changed
file's module (90) and of its top module (50), then the rest.

## Alternatives

- Stopping running tests at the first failure, with or without the slowest last: measured
  before, no gain.
- Fewer or more test threads: measured, no difference.

## Consequences

Only the order changes. A mutant that survives, and the unmutated baseline, run every test. A
mutant that no nearby test catches costs what it did before. A new `.config/nextest.toml` in the
tree ranks above the gate's file, so a priority set there would win over this order.

Measured on five shards of the 487-mutant change and two of a 46-mutant one: caught mutants took 0
to 9 s of test on average, against 18 to 47 s, mutant time against the same runner's baseline test
fell by about half on the larger change, and all verdicts were the same as in the original runs.
