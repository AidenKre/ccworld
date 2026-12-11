# 0104. The bench judges per 200 ms period

Date: 2026-12-10
Status: accepted

## Context

Every per-frame budget was set at 5 frames a second. Drawing 10 times a second would halve a
mean per frame while the app and the terminal do more work.

## Decision

- `bench::schedule::Schedule` says when frames are painted: 5 a second (a frame a tick) or 10
  (one more 100 ms after each tick). `--frames` counts ticks, so both cover the same time.
- A period is the 200 ms starting at a tick. The mean time, changed cells and bytes budgets
  are judged on periods; the p99 is judged on single frames. At 5 a second the two are equal.
- A second is five periods, so it is printed and recorded and has no budget of its own.
- A section is given a `Plan`: the ticks and the schedule.

## Alternatives

- **Judge per frame and add per-second budgets.** That states new budget numbers.

## Consequences

A figure keyed `bytes_per_frame`, after its budget, holds bytes per period. The live bench runs
the app, which draws 5 a second whatever `--fps` says.
