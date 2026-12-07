# 0014. The animation's time never runs backwards

Date: 2026-12-05
Status: accepted

## Context

The sea and every other time-driven layer are a function of the time handed to the scene,
which was the wall clock minus the start time. The wall clock steps back (NTP, a manual
change), and a step of a few seconds moved the whole sea phase in one frame: 612 changed
cells in a frame where CONSTRAINTS rule 6 allows 10% of the cells (hunt-bug-4).

## Decision

`App` keeps its own animation time. It advances by each forward step of the wall clock and
ignores a backward step of any size; the next tick carries on from the new reading at the
normal rate. A step back of a few milliseconds and one of hours are treated the same, so the
animation neither jumps nor waits for the clock to catch up (a hold-until-passed rule would
freeze the sea for hours after a manual change). A step forward is still followed, so
the sea moves on at once after a suspend.

## Alternatives

- **Hold the last time until the clock passes it.** Right for a small step, but freezes the
  animation for as long as the clock was set back.
- **A monotonic source such as `Instant`.** Not testable with the fake clock the loop and the
  hunt drive, and it would drift from the wall clock the rest of the app reads.

## Consequences

Animation time can lag the wall clock by the sum of all backward steps. Nothing shows
wall-clock time through it: clock readings, ages and polling intervals still use `now_ms`.

Following a forward step at once means the frame after it may change many cells: the sea
moves on by the whole step. The owner accepted that one-frame burst on 2026-12-07 (hunt seed
821412, two 5 s steps in a row); the hunt's rule 6 leaves exactly that frame out of the budget.
