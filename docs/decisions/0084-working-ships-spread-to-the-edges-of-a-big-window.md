# 0084. Working ships spread to the edges of a big window

Date: 2026-12-09
Status: accepted; supersedes the spread rule of 0058; 0175 changes it for the south row and near islets

## Context

Under record 0058 a fishing slot moved out by half of the extra water, the two columns of a
side and row made the same move, and the middle rows never moved up or down. In a big window
the working ships stayed bunched round the island with empty sea beyond them, and the sixth
working ship lay beside the second at the south-west while the north-west was empty
(issue #280). The owner approved spreading working ships to the edges.

## Decision

The sixth and seventh fishing slots swap, so the first six numbers take one slot of every side
and row and six working ships never lie side by side; at 136 x 40 that is the inner column. In
any window bigger than 136 x 40 (any spread at all) each of the first six instead takes the
slot of its side and row that lies nearer the side edge, and the number it shared that side and
row with takes the other: the first six working ships lie at the edges and the seventh to
twelfth inside them, 166 units further in at 272 x 80 and 289 at 400 x 120. Only numbers change hands;
the two slots of a group differ only in where they lie, and a resize snaps ships to their slots
as before, so a number may lie in the other column after one. The outer column moves out
until it lies 68 world units (35 pixels) inside the side edge of the picture, never in: a
ship with the fleet's six dories out reaches 33 pixels to a side, and at 136 x 40 the column
lies 40 units in, so it stays put until the window shows 28 more units a side. The inner
column moves half as far, so the columns of a side move apart. Down, the rows stretch with
the sea: the north row moves up by all of the extra sea above (it keeps its 42 units below
the sea's top), the south row down by all of the extra below (28 units above the bottom), and
the middle row by its share between them (48 / 156 of the way), so it moves with a taller
window. A group (side and row) that would land on closed water keeps the furthest sixteenth
of its move across at which some sixteenth of its move down is open, then the furthest down.
Berths, the anchorage, `Spread`, a slot's `row`, `Layout::set_view` and the snap on a resize
are as in 0058.

## Alternatives

- **Scale every fishing slot with the window.** The inner column would move as far as the
  outer and stay close to it, which is the bunching this replaces.
- **Keep the first six in the inner column and move it to the edge.** The outer column would
  then have to go inside it, crossing it at some width, and the two columns would pass within
  the least gap of 136 x 40 there.
- **Swap only once the window is wider than 136 columns.** A window 136 columns wide and
  taller than 40 rows would keep the first six 89 units from the edge where 39 is free.
- **Space the three rows evenly in a big window.** The middle row is not halfway at 136 x 40,
  so it would move there at once, or need a second rule for when to start; keeping its share
  between the north and south rows leaves 136 x 40 unchanged and needs no limit.
- **Cut the move across and down by one fraction, as 0058 did.** An islet below the south
  row at medium sizes then held the outer column far from the edge in windows up to 264 x 46;
  shortening the move down before the move across keeps the move across whole in every window
  wider than 181 columns.

## Consequences

- At 136 x 40 only the swap changes; at 272 x 80 and 400 x 120 the first six lie 68 units
  from each side, with the next six 234 and 357 units in, and the north and south rows 42
  and 28 units from the sea's top and bottom.
- The moves only grow outward and downward from the island's middle, so no two slots come
  closer than at 136 x 40 (the layout tests sweep 136 x 40 to 420 x 130 and three bigger
  windows up to 4000 x 1000).
- In windows less than about 15 columns wider than 136, in windows 136 columns wide and taller
  than 40 rows, and in some up to 181 x 60 where an islet shortens the move, the outer column
  has not moved out yet and lies 39 to 68 units from the edge; the first six lie there. The
  ships do not move for their dories: a dory whose slot would put any of it, its lantern's glow
  or its sway past the side edge fishes inside the picture instead, on its ship's inner side
  when nowhere nearer is open (record 0049). The layout tests check every slot, the outer
  column included, for a ship cut off at the sides, and the ship with all twelve dories out at
  sample sizes from 136 x 40 to 272 x 80.
