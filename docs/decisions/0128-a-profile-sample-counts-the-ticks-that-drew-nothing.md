# 0128. A profile sample counts the ticks that drew nothing

Date: 2026-12-12
Status: accepted

## Context

While ccworld's tab is hidden nothing is composed or presented (decision 0099), and a paused
tick records no frame. A profile run therefore held seconds with a CPU figure and no frames,
and the report averaged them into every figure, so the owner's real hour could not be
split into the time the picture was in sight and the time it was not. The footprint and CPU
judged against the budgets of goal 2 are the figures of the picture being drawn.

## Decision

- Each sample line carries `hidden_ticks`: the ticks of its window that drew nothing because
  the picture was hidden. The header's `format` stays 1: the member is added, none is changed,
  and a reader that does not know it passes it over.
- The report calls a sample hidden when `hidden_ticks` is greater than `frames`, so a window
  that was mostly hidden counts as hidden and a tie counts as drawn. A line without the
  member, as in every run written before this, reads as drawn.
- The report prints `N s hidden` always, and when it is more than 0 a table of drawn against
  hidden (CPU, memory, footprint, frame figures). The JSON has `hidden_ms` and `by_visibility`.
  The whole-run rows still cover all time.

## Alternatives

- **A hidden flag per sample.** It would lose how much of a window was hidden, which a count
  keeps, and a flag cannot say it was both.
- **Splitting a mixed sample by its share of ticks.** Exact, but the CPU and footprint of a
  window are one reading and cannot be split. The footprint is read every 11th sample and
  stands for the time since the previous reading, filed under the side of the sample that
  carries it, so up to about 11 s at each edge of a hidden stretch can land in the other row.
  That is small against an hour.
- **Raising `format` to 2.** Nothing reads it, and the build name (decision 0122) was added
  without a raise.

## Consequences

- A figure for goal 2 can be read for drawn time alone, in the drawn row. The rows above it
  still cover all time, hidden time included, and the report says so.
- `hidden_ticks` is a count of ticks, so it is comparable with `frames` only while the loop
  draws a frame on every tick it does not pause; a tick that skips drawing for another reason
  would read as drawn in the report.
