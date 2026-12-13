# 0063. Stars, swell and snow scale with the window, and past 86,400 cells the output stops growing

Date: 2026-12-09
Status: accepted (the snow part is superseded by 0126)

## Context

After records 0054 and 0055 a window can be any size from 136 x 40 cells, but the stars, swell
streaks and snowflakes were fixed counts, so a bigger sea looked emptier. The owner approved a
mean of 100,000 bytes a frame for the bigger windows (tracking issue #217, issue #218) and
wanted the far sea animated more sparsely past the size that fits it (issue #223). On
2026-12-09 he made the budget unconditional: a mean of 100,000 bytes a frame at any window size, and later that 4000 x 1000 is the largest
window the app supports; nothing above it is optimised, supported or measured.

`ccworld bench --frames 200` now prints a line for the full fleet (12 ships at the plan limit:
catch, dories, fire, frost, ice, the alarm and a voyage) at 136 x 40, 204 x 60, 272 x 80 and
408 x 120. Measured on an Apple M4 Pro, macOS, release binary, load average 7 to 10 from other
agents' builds, 4 runs; bytes and cells are the same every run, times are not:

| Size | Scene build | Frame, compose + diff | Changed cells | Bytes a frame | Process RSS after the size's phase |
|------|-------------|-----------------------|---------------|---------------|--------------------|
| 136 x 40 | 4.1 ms | mean 203 to 211 us, p99 551 to 584 us | mean 434 (7.9%), p95 992 | mean 13,505, p95 30,041, max 51,148 | 24.8 to 26.4 MB |
| 204 x 60 | 9.5 ms | mean 339 to 351 us, p99 905 to 946 us | mean 686 (5.6%), p95 1,808 | mean 19,671, p95 51,221, max 71,656 | 25.6 to 26.7 MB |
| 272 x 80 | 17.0 to 17.3 ms | mean 502 to 519 us, p99 1,353 to 1,447 us | mean 1,040 (4.7%), p95 2,987 | mean 28,186, p95 82,686, max 103,962 | 25.6 to 29.1 MB |
| 408 x 120 | 38.8 to 39.3 ms | mean 942 to 959 us, p99 2,524 to 2,580 us | mean 2,004 (4.0%), p95 6,301 | mean 50,857, p95 160,350, max 187,440 | 35.5 to 37.7 MB |

The whole bench process peaks at 35.7 MB (`/usr/bin/time -l`). The RSS column is the whole
process after each size's phase, so it includes the earlier phases (the basic and full lines at
272 x 80 run first) and is not a figure for the size alone; on macOS it is the current size
from `ps`, not a peak (on Linux, the kernel's high-water mark). Only the step to 408 x 120
shows a size's own memory. Also measured once, outside the bench's four: 137 x 43 (mean 13,704 bytes, 7.5%
changed), 400 x 120 (49,939 bytes, 4.0%), 540 x 160 (80,536 bytes, 3.8%) and 600 x 180
(97,051 bytes, 3.7%), all before the caps below. Bytes grew about in step with the area, so 90,000 bytes lies between 540
x 160 and 600 x 180. Thinning the swell alone did not keep the budget (see Consequences), so
the snowfall, the alarm beam and the aurora were capped as well.

## Decision

- **Counts.** Stars are `60 * w / 272`, swell streaks `600 * w * (bottom - hz) / (272 * 122)`
  (the sea's rows; `h - 38` for a sized view) and snowflakes `240 * w * h / (272 * 160)` (10 in
  240 of them large), with `w` and `h` the picture's pixels. At 272 x 160 pixels, 136 x 40
  cells, they are 60, 600 and 240, the random draws are the same, and every 136 x 40 frame is
  what it was. A fine view (k = 2, which only the gallery and pins paint) keeps its own counts.
- **Thinning.** `FULL_DENSITY_CELLS` is 86,400, the area of 540 x 160, the largest measured
  window whose bench mean (80,536 bytes) stayed under 90,000. In a picture of more cells, a
  swell streak inside the centred rectangle of that area, in the picture's shape, is always
  drawn; one outside it is drawn with the odds of that area to the picture's, decided from the
  streak's number so the same streaks stay. Its random draws are made either way. Past review
  the odds are squared (two draws must both pass): with the odds alone the streaks kept
  outside grew to as many as the rectangle holds, and an open sea passed 100,000 bytes.
- **The three other things that grew.** Past the same area the snowfall keeps the count it has
  there (3,811 flakes, 158 of them large: `flake_counts` takes the area up to
  `FULL_DENSITY_PIXELS`), the alarm beam's shafts stop at 432 pixels (0.4 of 1080, the width of
  540 cells; `View::beam_reach`) and the aurora is repainted every second sea step at more than
  1080 cells across, every third at more than 2160 and so on (`aurora_hold`), so the cells it
  rewrites a second stay about what they are at 1080; the glints it casts on the sea are held
  with it. A picture within 540 x 160 cells is what
  it was, so every pin at 136 x 40 and 272 x 80 holds.
- **The bench's four sizes** are 136 x 40, 204 x 60, 272 x 80 and 408 x 120, all under 100,000
  bytes a mean and under 10% changed cells; a test holds them and pins the share of changed cells
  at each (78, 56, 48 and 41 tenths of a percent). A second test holds 680 x 200 under it over
  80 counted frames (four sea steps and two turns of the beam; 0.9 s at opt-level 1, the
  profile of the mutation gate); larger sizes are recorded, not run.

## Alternatives

- **A smaller area at full density**, so thinning shows at 408 x 120. Rejected: the four sizes
  are already well under the budget (50,857 bytes at 408 x 120), and thinning a sea that fits
  only makes it emptier.
- **Decide the odds from the streak's position**, not its number. A streak outside the
  rectangle would then be drawn or not by where it drifts to, and flicker at every sea step;
  by number it stays or goes for good (only crossing into the rectangle changes it).

## Consequences

- **The swell is not what costs bytes in the full fleet.** Its sea is frozen over and the ice
  hides the swell. With only the swell thinned, the mean at 680 x 200 was 119,544 bytes
  whether the full-density area was 1,000 cells or 10 million: the snowflakes, which move on
  every 0.8 s step, cost about 14 bytes each, and the alarm beam rewrote the cells of both
  shafts at every turn, so its share grew with the square of the width. The aurora costs a
  strip of cells per column at every sea step, so it grew with the width.
- **What the means are now** (`ccworld bench` method, 200 frames after 30 start-up frames, the
  same every run; measured by a one-off harness that calls the bench's measure function with a
  size, because `ccworld bench` takes none). Full fleet: 80,536 at 540 x 160, 81,241 at
  600 x 180, 82,456 at 680 x 200, 86,471 at 1000 x 400, 89,822 at 2000 x 600 and 93,690 at
  4000 x 1000; before, 97,051, 119,544, 299,135, 891,648 and 2,913,335 at the last five of
  those. Basic fleet on an open sea, the worst case: 85,598 at 540 x 160, 94,766 at 680 x 200,
  95,522 at 720 x 210 (the highest of the sizes tried), 90,852 at 1000 x 400, 88,007 at
  2000 x 600 and 85,138 at 4000 x 1000; with the swell thinned by the odds alone it was
  123,813 at 680 x 200 (before the snow, the beam and the aurora were capped), then 98,212,
  111,240 at 1000 x 400 and 117,016 at 4000 x 1000. Changed cells stay under 4% (full fleet)
  and 5% (open sea) of the window past 540 x 160.
- **The limit.** The budget is held up to 4000 x 1000 cells, the supported maximum. Above it
  nothing is supported or measured (a full fleet at 8000 x 1000 measured 98,301 once, before
  the glints were held; the open sea was not tried again).
- **What a large window looks like.** The snow is as thick as at 540 x 160 and so sparser
  over a bigger sky; the alarm beam is as long as at 540 x 160; the aurora moves in longer
  steps (8 s at 1100 columns, 12 s at 2200). The first two are not visible at ordinary sizes.
- The gallery entries of windows bigger than 136 x 40 (`window-137x43`, `window-272x80`,
  `window-sizes`, `resize-snap`) are re-pinned; the 38 others are unchanged.
- The scene build takes 39 ms at 408 x 120 and about 8 ms for each 10,000 cells; it runs on a
  resize, never on a tick.
- The live bench stays at 272 x 80.
