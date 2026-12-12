# 0123. The snow runs on a clock of its own: a frame 100 ms after each tick that redraws only the flakes

Date: 2026-12-12
Status: accepted (the paragraph on a box open over the harbour is superseded by 0126)

## Context
Medium, heavy and extra heavy snow (decision 0112) have a layer that changes every 100 ms,
twice as often as the 200 ms tick. Drawing it only on ticks shows it at 5 frames a second;
drawing a whole frame every 100 ms doubles the poll, compose, encode and diff work for a
change that touches a few hundred cells. Goal 3 asks for output under 50 KB a frame at extra
heavy and frame work under 1.5 ms at 408 x 120, half of each budget.

## Decision
There are two clocks. The tick (every 200 ms) is unchanged. When the snow has a layer at 10
frames a second (`Snow::is_fast`), a snow frame falls due 100 ms after each tick. It polls
nothing, advances no fleet, sends no notice and lays out no label. It restores the flakes of
the last frame, paints the flakes of its moment, replays on the cells they touch the blends
drawn after the snow (ring of light excepted), encodes those cells and presents them
(`Composer::snow_frame`, `Terminal::present_touched`). Its picture equals, cell for cell, a
whole compose of the last tick's inputs with the snow at that moment.

A snow frame may not: wait for or delay a tick or a key (a frame still owed when a tick is
due is dropped, never queued); move the animation clock (its moment is derived and never
below the last frame's, decision 0014); draw while the picture is out of sight. It falls back
to a whole compose with the snow at its moment when the window changed size, when a ring of
light is out, or when nothing was composed yet. It also does so while the settings screen or
token table is open, and for the one frame after one was shut: a box is drawn whole over the
frame, so patching cells under it would leave holes, and a box holds enlarged chars the
touched-cell path leaves to the whole diff. While a box is open, with a fast snow, the rate of
whole frames therefore doubles from 5 to 10 a second, and the token table can stay open
indefinitely. This is not measured: the bench has no scenario with a box open. An estimate,
not a figure, puts the process's CPU at about 1.7 to 1.9% against the 2% budget of
CONSTRAINTS.md. It is not user-visible until #315 turns a fast snow on in the app. The
profiler and the over-run log count a snow frame as a frame with its own times.

A frame drawn for a key keeps the snow at the last moment shown, so the snow also moves on
key frames; decision 0120 said the snow moved on ticks alone.

## Alternatives
- A whole compose every 100 ms: simplest, but twice the work of the tick for every user of a
  fast snow.
- A second canvas layer only for flakes: the blends after the snow (pulse, bars, markers,
  text shading) act on the pixels under the flakes, so the layers would not match a whole
  compose.
- A smaller tick: costs the poll and the layout as well.

## Consequences
Memory costs something only for a fast snow. The composer keeps one more canvas (the picture
after the snow, before the blends: 3 bytes a pixel, 8 pixels a cell, so 1.2 MB at 408 x 120)
and the app keeps the frame shown (16 bytes a cell, 0.8 MB at 408 x 120), beside the copy the
terminal adapter holds. For the other snows `App::shown` is not kept and the canvas copy is not made, so
the running process does not change, and the app still uses today's snow until the setting
lands. The composer also keeps the text cells of the last frame for every snow, 12 bytes for
each char of label text, a few KB. RSS was not measured. A change to any blend after the snow
must go through `ui::compose::frames::Trace` or the snow frame will differ from a whole
compose; the equality tests over 50 frames per level catch it. The encoder and diff still look
at every cell where a whole frame is drawn, since the cheaper memo and diff (#306, #307) are
not merged, and `ccworld bench --floor` (#300) does not exist yet. The bench's frame between
ticks is a snow frame for a fast snow and a whole frame for the others.
