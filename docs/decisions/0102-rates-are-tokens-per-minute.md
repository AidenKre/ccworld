# 0102. Rates are tokens per minute, over the last minute

Date: 2026-12-10
Status: accepted
Supersedes in part 0100, the 30 s span, and 0098, the label's wording and the room kept for
its figure.

## Context

The owner wants tokens per minute for every session: "It'll react slower, but it'll be a more
useful metric at a glance." Replies land whole, often tens of seconds apart, so a per-second
average over 30 s jumped between zero and a burst.

## Decision

- The figure is the output tokens, the session's own and its subagents', counted (as 0100 says)
  in the last 60 s. It is that sum, not a shorter span scaled up.
- It is written `840/min`, `1.4k/min` below ten thousand, then `14k/min`, cut off and
  never rounded up. The top bar's total is written the same way.
- The keeper's label keeps four cells for the rate's figure (`keeper NNNN/min`); the other
  figures keep three, as in 0098.
- The catch levels stand for the same throughput as before: none below 60/min (it was 0 t/s,
  which meant under one a second), steady from 1,800 (30 t/s), heavy from 5,400 (90 t/s).

## Alternatives

- **The 30 s sum doubled.** Quicker, but not the tokens of any minute.
- **`1.4k t/min`.** Two cells wider than `t/s`, which pushed a crowded window over its budget
  of changed cells a frame while ships sailed.
- **Rounding to the nearest.** 9,950 would read `10.0k`, one cell wider than the room kept.

## Consequences

A steady throughput reads and fishes as before. A lone reply reads half as fast as it did over
30 s, for twice as long.
A ship's label is as wide as it was for the same figure, and wider only where the figure is
longer. A rate of a million a minute or more takes more than the four cells, and the keeper's
label then grows to the right.
