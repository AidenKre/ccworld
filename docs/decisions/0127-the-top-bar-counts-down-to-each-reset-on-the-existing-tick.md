# 0127. The top bar counts down to each reset on the existing tick

Date: 2026-12-12
Status: accepted

## Context
Goal item 11 asks for a live countdown beside each usage window's "resets 13:05" in the
top bar, using spare room and hiding first when the bar is tight. Under 48 hours it shows
seconds, so the bar changes every second even when nothing else does, and the CPU, bytes
written and changed-cell budgets in `CONSTRAINTS.md` must still hold. The brief proposed a
once-a-second wake-up (the display changes only once an hour from 48 hours, so a slower
wake there) and a partial present of only the top-bar cells, like the snow frames of
record 0123.

## Decision
- The countdown is part of the whole frame composed on the ordinary tick. `run` already
  ticks every 200 ms and diffs each frame against the last, so a countdown computed from
  the tick's moment changes one or two cells a second and nothing else. No new wake-up, no
  partial-present path and no change to the run loop, the snow clock or the redraw path
  were needed. Measured at 136x40: one changed cell per second, on row 0.
- Nothing is composed while drawing is paused, so the countdown costs nothing then. Key
  frames and snow frames reuse the last tick's moment, so the countdown keeps the value of
  the last tick between ticks. The animation clock is not touched (record 0014).
- The text is pure and lives in `ui/countdown.rs`, which does no I/O and takes the reset and
  the moment in whole seconds. From 48 hours: `3d 4h`. Under 48 hours: every unit from the
  largest non-zero one down to seconds (`1d 23h 59m 59s`, `4h 03m 12s`, `1m 00s`, `58s`);
  a unit larger than the first non-zero one never shows. Units after the first have two
  digits so the text keeps its width while it counts. At or after the reset no countdown is
  shown. It is a duration, so a clock change does not matter.
- It is shown for the five-hour and seven-day windows, in the quiet tone and in brackets
  after the reset time, not for the plan limit. The reset time still goes through
  `clock::time_of_day` with the Hours setting (record 0124).
- "Tight" is a ladder in `ui/hud/bar.rs`: both countdowns, the five-hour one only, none.
  The first step at which the bar fits and the notices beside it still fit whole is used,
  so the seven-day countdown goes first, then the five-hour one, then the bar is cut as it
  was before. A countdown is never the reason a notice is dropped.

## Alternatives
- A wake-up every second and a partial present of the bar. Rejected: the loop already
  wakes every 200 ms, and the diff already writes only the cells that change, so a second
  path would add code for no byte saved. The numbers are in the pull request.
- Show seconds only in the last hour. Rejected: the owner asked for every non-zero unit
  with seconds under 48 hours.
- Pad nothing. Rejected: the text to its right would shift each time a unit went from
  two digits to one.

## Consequences
- The top bar changes every second under 48 hours, so a recording of the screen or a
  window diff sees a change when nothing else moves. Over 48 hours it changes once an
  hour at the same place (the text has days and hours only).
- A window with no reset time, one already reset, or a narrow bar shows no countdown and
  looks as it did.
- The gallery entry `reset-countdown` pins the boundaries, and the HUD and clock entries
  show the countdown newly because they draw a window that has not reset.
- A reason to revisit: a tick slower than a second (the countdown would skip), or a top bar
  that must be byte-identical between ticks.
