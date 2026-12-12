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
  the largest share asked for since the first ice showed, times n over 10, where n is the number of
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
- It is a function of the clock and the share asked for alone, so nothing waits for it: the
  ships and sea move as usual and no input is held back.
- A start-up whose first frame with ice is drawn after `OPENING_MS` (10 s) of the clock snaps
  the ice in: an app that was busy or asleep at its start shows the reading as news, not as
  an opening.
- A share that rises during the growth raises the ramp's target to it, so the growth still
  ends exactly at the share asked for, 4 s after it began; a fall is shown at once.
- `ccworld bench` composes with a growing composer, so its start-up lines include the growth.
  Its recorded frames begin after six seconds and are unchanged.

## Alternatives

- **A growth inside `Scene`.** The scene is rebuilt on every resize, so it could not tell a
  start from a resize without being told, and the state would need to be copied across.
- **A ramp of 100 share per step, the same at every share.** A low share would then be reached
  in under a second (0.8 s at 20%), which is hardly growth. Capturing the share at the start
  gives the thaw's 4 s at every share, and `min` with the share asked for keeps a setting
  changed mid-growth from jumping past the ramp.
- **Smaller steps (200 ms).** Smoother, but each step rebuilds the ice layer: twice the
  rebuilds, twice the time spent in them.
- **A cache of every pixel's spot, or of the step at which each pixel freezes.** It would make a
  step nearly free but holds 12 bytes a pixel for the growth (4.7 MB at 408 x 120, 380 MB at
  4000 x 1000). Telling most pixels' zone from their distance alone (`ice::Sure`) got a step
  from 9 to 10.7 ms to 2.6 to 4.5 ms at 408 x 120 with no memory, and the same picture.

## Consequences

Each step still rebuilds the layer, but a pixel whose distance on the pool's ellipse is well
inside the pool or well outside the pack ice is not worked out (the ring round the edge is):
the layer of a 408 x 120 window went from 8.6 to about 3 ms, with every pixel of every zone
equal to the full rule (a test over six window sizes and many shares, rises and thaws), so no
other picture changed and no pin moved.

Measured with a one-off harness over the bench's own loop (full fleet, 99%, frames 1 to 29
of the start-up, the first full paint left out, minimum of 3 runs a frame), without the growth,
with it before and with it after that speed-up:

| window | mean us | max us (p99) | changed cells | bytes mean |
|---|---|---|---|---|
| 136 x 40 | 255, 513, 377 | 479, 1118, 712 | 18%, 21%, 21% | 28.1 KB, 30.9 KB, 30.9 KB |
| 272 x 80 | 538, 1829, 1016 | 1013, 4604, 2194 | 7%, 11%, 11% | 44.4 KB, 53.0 KB, 53.0 KB |
| 408 x 120 | 976, 4056, 1991 | 1994, 10562, 4472 | 5%, 9%, 9% | 68.0 KB, 84.6 KB, 84.6 KB |

The first full paint is the same with the growth or not apart from the sea: 570 KB at 408 x 120
with an open sea against 397 KB with ice already on it, so over the whole 30-frame start-up
window the bytes mean at 408 x 120 is 100.8 KB with the growth against 78.9 KB without. A
measured lower bound of what the growth writes (one scenario, by a one-off harness) is every cell the ice covers being written once: the 408 x 120 picture
before the growth and after it differ in 47,134 cells (526 KB) against 13,120 (281 KB) without
the growth; the growth wrote 50,000 more cells (483 KB more) in its frames, about 1.5 times
that lower bound, because a cell is written when the loose floes reach it, again when the rim does,
and again when the fill does. The recorded frames of `ccworld bench`, which begin after the
start-up, are unchanged.

CPU was not measured, only the time of compose and diff a frame.
