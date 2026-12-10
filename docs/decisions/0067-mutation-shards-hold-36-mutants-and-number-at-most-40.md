# 0067. Mutation shards hold 36 mutants, and a change takes at most 40 of them

Date: 2026-12-10
Status: accepted; supersedes the shard size and count of 0012

## Context

0012 gave one shard per 60 mutants, at most 16. CI run 48408707205 (pull request 269) had
1,418 mutants, so 16 shards of 83 to 89. Thirteen were cancelled at the 60-minute job limit
and one failed on a flaky test in its baseline, so the change had no score.

Measured from the job logs, with the shards' mutant lists rebuilt by
`cargo mutants --list --shard k/16` on the run's merge commit (cargo-mutants prints only
missed and timed-out mutants, so a cancelled shard's rate is an upper bound):

| Shard | Finished | Mutants reached | Minutes after baseline | Seconds a mutant |
|-------|----------|-----------------|------------------------|------------------|
| 6 | yes | 89 | 56.2 | 38 |
| 15 | yes | 83 | 53.8 | 39 |
| 4 | no | 77 | 57.8 | at most 45 |
| 3 | no | 51 | 40.8 | at most 48 |
| 7 | no | 62 | 56.5 | at most 55 |
| 5 | no | 41 | 49.6 | at most 73 |
| 12 | no | 42 | 50.9 | at most 73 |

The slow shards are those with many missed mutants, each a full test run of 70 to 130 s, and
timeouts, 190 to 310 s each. Slicing keeps a file's mutants together, so they cluster. Checkout,
cache and the unmutated baseline (78 to 136 s build, 37 to 61 s test) took up to 4 minutes.

## Decision

One shard per 36 mutants, from 1 to 40 (`PER_SHARD` and `MAX_SHARDS` in
`scripts/mutation-gate.mjs`). At the slowest rate seen, 73 s, 36 mutants take 44 minutes, about
48 with setup; at the finished shards' rate, about 28. Every mutant is still tested and scored,
the job limit stays at 60 minutes and the minimum at 80%.

## Alternatives

- 24 shards of about 60: 60 mutants at 73 s is 73 minutes, past the limit.
- 45 mutants and 32 shards: 45 at 73 s is 59 minutes with setup, with no margin.
- 35 mutants: 1,418 mutants would need 41 shards, a third wave of one runner.
- A longer job limit, larger or self-hosted runners: not ours to change here (0012).

## Consequences

The account runs at most 20 jobs at once, so 40 shards run in two waves. For a change like
run 48408707205 the mutation stage takes about an hour (two waves of about 30 minutes) and up to
about 96 minutes if every shard is as slow as the slowest seen, before `check-full`'s own
15 minutes. While it runs, other pull requests queue. A change of more than 1,440 mutants gets
shards of more than 36, and past about 1,800 a slow shard can reach the limit again: split such
a change. Revisit when the shards' logs show a different rate.
