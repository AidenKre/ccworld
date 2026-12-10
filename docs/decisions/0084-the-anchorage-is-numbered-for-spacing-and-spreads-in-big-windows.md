# 0084. The anchorage is numbered for spacing, and spreads in big windows

Date: 2026-12-10
Status: accepted

## Context

0040 numbered every area's slots round the island in turn, nearest the middle first. In the
anchorage that put the first four ships in pairs side by side, 41 world units apart, and six as
two clumps of three with the rest of the water empty. Reordering the same twelve positions
still left six ships with neighbours, and the owner rejected it: "six idle ships still bunch
together too much. There is so much room for them to spread out."

The water round the island that an anchored ship can use at 136 x 40 is bounded by the pier
(rows 1 and 2, east and middle), the fishing slots, which a stopped ship keeps 64 units from,
and the full sea ice, which reaches x 15 and x 278. That leaves the north row from x 34 to
238, the south row from about 50 to 222 if the first working ship in the south-west is not to
have a neighbour, and row 2 west of the island.

## Decision

The anchorage's order is chosen for spacing, not for going round in turn. The first six take
the ends and the middle of the north and south rows (north x 34, 136, 238; south x 50, 136,
222), opposite corners first, starting in the north-east, nearest the first fishing slot and
the eastern berths, so the first ship to stop has a short way in. The next four split the rows' gaps, north and south in turn;
the last two lie west of the island in row 2. The least distance between the first n anchored
ships is 244, 156, 156, 102 and 86 units for two to six, and 51 down to 43 for seven to twelve,
where it was 41 from three ships up.

In a window bigger than 136 x 40 the anchorage spreads by half as much as the fishing grounds
(`anchorage_slots`): each row stretches out from the island's middle, by a quarter of the extra
half-width at the outer slots, and the north and south rows move apart by a quarter of the
extra sea. All twelve slots take the same share of their moves, so no two come closer than
at 136 x 40; the share is cut short where it would land a slot on land or the works, or
within 64 units of a fishing slot, whose own move may have been cut.

The numbering rule of 0040 is unchanged: the n ships of an area hold its first n numbers, and
at most one ship moves for each that leaves.

## Alternatives

- Reorder the old twelve positions: tried first, rejected by the owner with six ships.
- Evenly spaced rows for every count: the slots are fixed and the first n must be a prefix,
  so the rows cannot be even for both three and six a row; the midpoints are the nearest.
- Keep the anchorage out of the full ice in big windows too: the north row then cannot move at
  all, so the anchorage would use none of the extra water, against the owner's request.

## Consequences

- Seven to twelve ships are as close as 43 to 51 units: the water beside the island at 136 x 40
  holds no more. The east side has no row-2 slot, because the pier fills it, so the last two
  ships both lie west.
- With full sea ice in a window bigger than 136 x 40, the outer anchorage slots lie under the
  ice edge, which only reaches x 15 and 278. Moving the ice's marks with the spread would fix
  that and is the reason to revisit this.
- The label of the last slot, west in row 2, can reach the start of the south wharf when it is
  long, as the labels of the south berths already do.
