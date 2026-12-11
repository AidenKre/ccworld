# 0111. The snow drifts on eddies and gusts, in integers, with a flake cap per level

Date: 2026-12-11
Status: accepted

## Context

Today's flakes all jump together every 0.8 s. The owner chose a mock-up in which flakes fall a
pixel at a time at their own moments, are pushed about by eddies and a big gust, and fade out
where they meet the sea, ten times a second. The mock-up was floating point and took 9.3 ms a
frame to work out at 136 x 40, against a budget of 3 ms for a whole frame. The owner set the
changed cells of light and medium snow at no more than 15%.

## Decision

- `world::snowfall` is the mock-up in integers (record 0003), with its random draws and column
  deal, so each flake is the mock-up's flake: over 1.4 million flake frames 99.48% were on the
  same pixel and all but 4 within one.
- The picture is a function of `t / 100 ms`. A flake keeps its last five column offsets and the
  eddies' hold at three instants of its fall, so a frame works out at most what is new: 0.06 to
  0.11 ms a frame for 1,455 flakes. What is kept changes no result.
- Flakes are in proportion to the picture's area, with a most for any picture. Per 272 x 160
  pixels and at most: light 485 and 1,100, medium 1,455 and 3,300, heavy 2,910 and 6,600, extra
  heavy 4,000 and 7,800. Changed cells bind medium at 136 x 40 (the full fleet at 10 frames a
  second, 100 ticks or more, is the busiest harbour); output bytes bind the larger windows.
- The scene and composer are told which snow by `set_snow`; today's is the default.

## Alternatives

- **The wind on a coarse grid in space and time.** It changes which instant a flake ticks over
  a pixel edge, and the grid grows with the window.
- **One density at every size.** Medium then writes 117,895 B a 200 ms at 408 x 120, over the
  100,000 B budget.
- **Floats with only exact operations.** Casting to a pixel needs a lint suppression.

## Consequences

Goal 3 asks for half of each budget, which is not met everywhere and is the owner's call. Output
is over 50,000 B a 200 ms with extra heavy at 136 x 40 and with heavy and extra heavy from
204 x 60 up; only fewer flakes or a cheaper way of writing cells lowers it. Work is over 1.5 ms
a 200 ms at 408 x 120 with medium and above, where two whole frames with no snow take about
1.5 ms: frames that redraw only the snow (#314) lower that.

Large windows are thinner than small ones: at 408 x 120 medium has a quarter of the flakes per
area of 136 x 40. A cheaper way of writing cells would let the caps rise. Memory is 64 bytes a
flake: 93 KB for medium at 136 x 40 and at most 0.5 MB at any level and size.
