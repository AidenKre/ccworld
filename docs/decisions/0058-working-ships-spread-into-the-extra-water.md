# 0058. Working ships spread into the extra water of a bigger window

Date: 2026-12-09
Status: accepted

## Context

After records 0054 and 0055 the harbour fills any window of 136 x 40 cells or more and ships
snap on a resize, but every slot is still where it is at 136 x 40: in a big window all the ships
stay bunched round the island and the extra sea is empty. The owner wants the stopped ships
close in and the working ships clearly farther out, so the extra water makes the harbour
easier to read (tracking issue #217).

## Decision

`Spread::of(&View)` gives how much sea the view shows beyond the 136 x 40 one, in world units:
`ex`, the extra visible half-width, and `ey_up` and `ey_down`, the extra sea above and below.
All three are 0 at 136 x 40 and never negative. A fishing slot left of the island moves left by
`ex / 2` and one right of it right by as much; a fishing slot of the north row (`ROWS[0]`)
moves up by `ey_up / 2`, one of the south row (`ROWS[3]`) down by `ey_down / 2`, and the middle
rows do not move vertically. Berths and the anchorage never move. Land is avoided by
shortening, not by a second rule for where slots may lie: `fishing_slots(&View)` tries the whole
move first, then fifteen sixteenths, and so on, and takes the first position where
`route::open_at` says a hull is on open water (the point and the centre of the grid cell
nearest it are clear, which is what `SeaGrid::open` answers, tested equal). At 136 x 40 the
move is nothing and the slots are the old ones. A sweep of every width from 136 to 420 and
every fourth height from 40 to 130, and the nine sizes where the whole move had landed a slot
on an islet or the skerry at (-60, 60), checks every slot against open water and the picture.
`Layout` makes the slots once per view. A `Slot` keeps its number,
mirror, label side and a new `row` field, the world y of its row in `ROWS`, which the spread
does not change: `Placed::berth` and so the walk keys' grid use the row, never the moved y, so
the north and south rows stay one line of ships for `h` `j` `k` `l`. `Layout` holds the spread
and gives each ship the slot of its number with the spread applied; `Harbour::resize` sets it
and tells `Motion`, which snaps ships again once the layout has given them their new slots, so
a resize sails nobody even though every fishing slot moved.

## Alternatives

- **Scale every slot with the window.** The stopped ships would drift away from the island
  and the pier, which is a fixed place, and the labels would no longer sit beside them.
- **Move every slot by the whole of the spread, with no check.** At about one size in ten the
  south row came down on the islets at (376, 192) and (-96, 194), or a middle-row slot slid on to
  the skerry; the shortening above keeps the move wherever it is open and shortens it only there.
- **Move slots by the whole extra instead of half.** The outer column would lie at the edge of
  the picture, with its label cut off; half keeps every hull and label inside it (the layout
  tests sweep sizes from 136 x 40 to 420 x 130).
- **Take the row of a slot from its y.** A moved north row is far from `ROWS[0]` in a big
  window, so it would be read as a row of its own; the walk keys would then visit the anchorage
  and fishing ships of the north in two lines.

## Consequences

- At 136 x 40 every slot, and so every frame, is what it was.
- A resize moves the working ships at once; the stopped ones lie still.
- The pictured walk cells of ships in a moved row are at the row's y, not at the ship's, which
  is only seen by the walk keys: they go row to row as before.
- The sea ice and the spotlight read the drawn ships, not the slots, and need nothing.
