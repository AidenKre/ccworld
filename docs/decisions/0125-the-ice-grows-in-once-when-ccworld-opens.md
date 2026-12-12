# 0125. The ice grows in once when ccworld opens, as a ramp on the share asked for

Date: 2026-12-12
Status: accepted

## Context

At start-up the sea ice appeared whole on the first frame: at 99% usage the harbour went from
nothing to nearly frozen between two ticks. The owner asked for it to grow in slowly, "probably
just a reversal of the animation of it breaking away" (the thaw of record 0085). The scene
cannot decide this alone: a resize builds a new `Scene`, and the clock never runs backwards and
is never mutated by drawing (record 0014), so the growth has to be a function of the clock the
composer is handed.

## Decision

- `world::ice::Creep` holds the growth. The composer that the app builds starts it `Waiting`;
  every other composer (tests, the bench's recorded frames, gallery entries) starts it `Off`
  and shows the share it is asked for.
- Between the share the usage asks for and the scene it puts a ramp, in whole numbers of share:
  the share asked for when the first ice shows, times n over 10, where n is the number of
  `GROW_STEP_MS` (400 ms, the thaw's step) gone by. The scene is told the smaller of the ramp
  and the share asked for now, so it sees ordinary rises, which it already snaps to, and its
  layer is built once per step like a thaw's. The growth lasts `GROW_MS` (4 s, the thaw's
  length) at every share, then the share asked for is the share shown and the picture is the
  steady one. The scene's floes are not part of it: a thaw strews floes as it melts, the
  growth only reveals ice.
- It plays once per start. It begins at the first frame whose share is above 0, if that frame
  is within `OPENING_MS` (10 s) of the clock's start; ice that first appears later, or any
  change after the growth, snaps as it always did. A resize replaces the scene but not the
  composer, so it does not replay the growth, and one during the growth carries on from the
  ramp's place. A changed setting or usage never shows more than the ramp during the growth
  and is followed at once after it.
- Nothing waits for it: keys act at once, the ships and sea move as usual.
- `ccworld bench` composes with a growing composer, so its start-up lines include the growth.
  Its recorded frames begin after six seconds and are unchanged.

## Alternatives

- **A growth inside `Scene`.** The scene is rebuilt on every resize, so it could not tell a
  start from a resize without being told, and the state would need to be copied across.
- **A ramp of 100 share per step, the same at every share.** A low share would then be reached
  in under a second (0.8 s at 20%), which is hardly growth. Capturing the share at the start
  gives the thaw's 4 s at every share, and `min` with the share asked for keeps a setting
  changed mid-growth from jumping past the ramp.
- **Smaller steps (200 ms).** Smoother, but each step rebuilds the ice layer, which costs 0.9
  to 1.1 ms at 136 x 40, 4 ms at 272 x 80 and 9 to 10.7 ms at 408 x 120 (measured at load average
  17); twice the steps doubled the time spent in rebuilds.

## Consequences

The growth costs one layer rebuild per step, as a thaw does. Measured with `ccworld bench`'s
start-up lines (`full`, 272 x 80, 30 frames, same machine, one build with the growth and one
without): mean frame 2.2 ms without, 3.3 ms with; changed cells mean 11% without, 14% with;
bytes mean 49 KB without, 61 KB with. Per frame, a rebuild takes about 1 ms at 136 x 40, 4 ms at
272 x 80 and 9 to 10.7 ms at 408 x 120 (a one-off harness over the bench's own loop, measured
under a high load average), so at 408 x 120 the rebuild frames reach the 10 ms frame budget for
four seconds at start-up, and the 408 x 120 start-up bytes mean (about 119 KB against 89 KB)
is over the 100 KB budget. The recorded frames of `ccworld bench`, which begin after the
start-up, are unchanged. A cheaper ice layer (the per-pixel pass in `zones`) would bring all of
it down, and is the reason to revisit the step.
