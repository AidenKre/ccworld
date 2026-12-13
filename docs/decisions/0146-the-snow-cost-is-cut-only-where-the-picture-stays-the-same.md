# 0146. The snow's cost is cut only where the picture stays the same

Date: 2026-12-13
Status: accepted

## Context
Measured 2026-12-12 with `ccworld bench --snow`: at 408x120 the whole-frame work of heavy
and extra heavy snow was 1.57 to 2.05 ms per 200 ms period against a 1.5 ms half budget, and
the bytes of heavy and extra snow from 204x60 up were 108 to 160% of the 50 KB half budget.
Profile of 408x120 extra 10 fps (macOS `sample`): the flakes' own work (`lean`, `offset`,
`paint_logged`) and the snow frame's bookkeeping (sorting the hit cells, text lookups, four
`memmove`s per hit cell) were the largest parts that were not the whole-frame encode.

## Decision
Cut only work that gives the same cells and the same bytes: the snow frame collects its hit
cells in a bit set (no sort), merges the text list against them, and copies a cell with a
fixed-size move; each wind slot keeps the turn last asked about. Anything that would change a
colour or a glyph is not done here.

## Alternatives
| Tried | Result | Outcome |
| --- | --- | --- |
| Bit set, text merge, `Canvas::copy_cell` | snow frame 693 -> 497 us, period 1850 -> 1627 us, 16.51 G -> 15.88 G instructions, bytes and cells identical | kept |
| Eddy slot remembers its turn | 15.89 G -> 15.62 G instructions, identical output | kept |
| Median of 5 by a network instead of sorting | 15.883 G -> 15.863 G, in the noise | dropped |
| Copying the wind slot out of the array | no change (the compiler already avoided it) | dropped |
| Snapping a cell's colours to the pen's colour when within 2 per channel | bytes 80,189 -> 74,628 (-7%), but work up and the picture changes | dropped: visible |

## Consequences
Bytes were not lowered by any lossless change; they come from the diff writer (#304, in
`crates/term`) and the encoder's choice of glyph and colours (#305), both of which alter what
is written. A lossless 256-colour or look-ahead choice is the open question there. At 680x200
the whole frame with snow off is already about 1.6 ms, so the half budget there depends on the
whole-frame cost (#306), not on the snow. Revisit when those land.
