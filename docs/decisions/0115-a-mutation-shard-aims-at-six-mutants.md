# 0115. A mutation shard aims at six mutants

Date: 2026-12-11
Status: accepted; supersedes the aim of 10 in 0110

## Context

A 45-mutant change took 12 minutes from its first job to its last check (run 48786161360): five
shards of 9, one of which had two missed mutants. Setup and the unmutated baseline took 137 to
223 s a shard, a caught mutant about 17 s, a missed one 75 to 124 s. The coverage parts and the
macOS tests ended by 6 minutes. The account runs 20 jobs at once.

## Decision

The plan takes one shard per 6 mutants, at most 15. The rule past 15 shards (one per 36, at most
40) and every limit and minimum stand.

## Estimates

Simulated from those costs with 20 job slots, a 6% miss rate, mean/90th centile in minutes from
job creation to last check; the model replays that run as 711 s against 717 measured. "Equal"
and "median" are a second change, of the same size or of 88 mutants, pushed just before.

| Mutants | Shards | Alone | Behind an equal one | Behind a median one |
|-|-|-|-|-|
| 9 | 1, then 2 | 7.3/9.4, then 6.5/7.6 | 7.3, then 6.5 | 7.3, then 9.8 |
| 45 | 5, then 8 | 9.0/11.2, then 7.8/9.7 | 9.0, then 10.4 | 11.2, then 12.2 |
| 90 | 9, then 15 | 10.2/11.6, then 8.5/10.1 | 13.9, then 13.8 | 13.9, then 13.8 |
| 150 | 15 | 10.7/12.7, unchanged | 17.1, unchanged | 15.5, then 16.0 |
| 490 | 15 | 22.5/25.2, unchanged | 36.2, unchanged | 27.0, then 27.5 |

## Alternatives

- 3 to 5: faster alone for under 90 mutants (45: 7.5 at 5, 6.9 at 3), but more jobs. Over the
  sizes of 26 recent changes, 5 put 2 points more runs under 10 minutes than 6, and 3 and 4 none
  over 5.
- 7 or 8: gentler on a second change, but fewer runs under 10 minutes at every share of overlap
  tried (none, half, all).

## Consequences

Over the same 26 sizes, changes of up to 150 mutants finish within 10 minutes in an estimated 88%
of runs alone (was 73%) and 67% with a second change running (was 58%). Small changes use more
jobs, so some overlaps are slower: the 9, 45, 150 and 490 rows behind another change. 0114 kept 10
for that reason; the gain alone is taken over it. 10 minutes is still not met by every run, nor by
large changes.
