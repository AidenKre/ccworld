# 0106. A frame is timed by part through marks the bench sets

Date: 2026-12-10
Status: accepted

## Context
Driving each part of a frame to its floor needs a time per part. The world and ui modules
must not read the clock, and a frame nobody is timing must not pay for the timing.

## Decision
- `world::mark` names the parts. `Scene::paint_marked` and `Composer` call an optional
  callback where each part ends; with none set that is one `Option` test (as in 0053).
  `Composer::set_marks` sets it, so `ComposeInput` is unchanged.
- Every part is marked once a frame, as run or as skipped. A skipped part gets no time and
  costs no clock reading. Work a part needs that runs before its turn (laying out the ships
  for the fleet, clearing the cells for the encoder) is marked as ahead of it and added to it,
  so the parts add up to the frame.
- `bench::parts` times a marked run of its own. The frame times the budgets judge stay those
  of the unmarked run; the parts are recorded figures with no budget.
- The `other` row is the time in no part, mostly freeing what compose built. Its share is what
  the others leave of 100%, so it also holds their rounding.

## Alternatives
- Timers inside `ui` and `world`: puts the clock in modules that are pure functions of time.
- A sampling profiler: not in the standard library, and one such run is what went stale.
- Marks at the start and end of every part: twice the readings, and the work between parts
  would have to be given to `other`.

## Consequences
- A new step of a frame needs a mark, or its time is counted in the part after it.
- `bench` paints each scenario it reports twice: once for the frame figures and once for the
  parts. A plain `bench --live` prints no parts, as it takes no matrix (0105): the process CPU in
  `CONSTRAINTS.md` is measured around that command.
