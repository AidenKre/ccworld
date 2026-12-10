# 0070. The keeper's label names the island

Date: 2026-12-10
Status: accepted

## Context

Record 0043 put the keeper's label by the lighthouse, where the ship labels' rules placed it:
above the tower, or beside it when ships lay there. Ships anchored above the lighthouse and
ships berthed by it carry their labels in the same rows, so the keeper's label read as one more
ship's. The owner asked for it to sit on the middle of the island instead, as the island's name
(issue 275).

## Decision

- While the keeper runs, its label is written across the middle of the island before any other
  label: on the cell row through the middle of the island's body (`geo::BODY`), centred on that
  middle, moved in only as far as a grid edge needs. At 136 x 40 "keeper working" takes row 21,
  columns 62 to 75; at 272 x 80, row 40, columns 130 to 143. That row is under the tower's foot,
  so the label never covers the lamp.
- Its cells follow from the window's size and the label's width alone, so ships coming and going
  never move it. Ship labels keep clear of it as of any taken cell, and keep off the tower as
  they did while the keeper runs. Corner marks are drawn after it, so a selection stays visible
  where its corner falls on the label's row.
- It is drawn on a shaded band (the top bar's shade at the opacity used for text over sea ice):
  over snow and houses the text tone reached only 3.9:1, and 7.1:1 with the band.

## Alternatives

- **Keep it in `place_labels_marked` as a narrow box** with the lighthouse's box moved onto the
  island. Its place would then still depend on which ships lie round it, and the island's middle
  rows are covered by the masts of the berthed ships, so it would wander off the island in a full
  harbour.
- **Pick the free island row nearest the middle each frame.** It would still move with ships.
- **No shade, as for ship labels.** Over the snow the words were hard to read.

## Consequences

- In a full harbour the label covers the tops of the masts of the ships berthed under the
  island; the ship labels themselves never cover a ship or the tower.
- `Marks::narrow`, which existed for the keeper's label by the tower, has no caller in the app.
- A change to the island's shape or position moves the label with it.
