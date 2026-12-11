# 0114. A short shard runs one mutant at a time

Date: 2026-12-11
Status: accepted; adds to 0110

## Context

A 46-mutant change took 12.5 minutes from push to last check, its five shards 6.4 to 11.7
minutes. cargo-mutants' second job starts with an empty target directory, so its first mutant
builds for 100 to 160 s. Two jobs share two physical cores, where two test runs at once finish
only about 5% sooner than one after the other.

Mutant time of one shard, same runner:

| Mutants | One job | Two jobs |
|-|-|-|
| 9 (EPYC 9V74) | 242 s | 272 s |
| 9 (EPYC 7763) | 296 s | 338 s |
| 33 (EPYC 9V74) | 459 s | 447 s |
| 32 (Xeon 8370C) | 700 s | 700 s |

On one runner 33 mutants took 398 s with two jobs and 453 s with three.

## Decision

A shard of fewer than 16 mutants runs one job; a longer one runs a job per two cores, as before.

## Alternatives

- Giving the second job a prebuilt target (`--copy-target` after `cargo nextest run --no-run`):
  it built from nothing all the same.
- Smaller shards (an aim below 10): shorter for a change alone, but a 46-mutant change would take
  12 of the account's 20 jobs instead of 9, and two such changes would queue.

## Consequences

Between 9 and 33 mutants the gain of one job shrinks from 30 to 42 s to nothing, and no size in
between was measured. Long shards keep two jobs so that a hung mutant stalls only one of them,
which is reasoning, not a measurement. The gate lists the change's mutants once more in each
shard, which builds nothing.
