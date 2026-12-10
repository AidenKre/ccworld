# 0049. Dories are seven and thirteen pixels long, in fixed slots, six at a time

Date: 2026-12-08
Status: accepted

## Context

The owner could not see the dories. At the coarse zoom (a 136 x 40 window, `View::new(1)`) the
view scale is 133, below the 159 step of the old `dory_size`, so a dory was 3 x 2 pixels of
brown: no bigger than a snow flake or an ice floe. The 5 pixel size was never reached. Spots
were hashed, so two dories of one ship could overlap, and a dory on the west side was drawn
from its spot to the right, into the hull.

## Decision

- A dory is 7 pixels long at the coarse zoom and 13 at the fine one, drawn from a hand-made
  grid (`world/dory/sprite.rs`): a pale warm sail on a dark mast, brown planks with a lighter
  top plank, a shadow and a little foam, and a lantern at the bow whose flame is the brightest
  pixel of the boat, with a glow of 3 or 5 pixels on the water. The sail is the only large pale
  thing on a small boat, and its dark mast and hull still show on sea ice.
- The limit stays six dories across the fleet (`FLEET_DORIES`). Bigger boats cost more bytes
  a frame, and the budget of `CONSTRAINTS.md` is the reason for the limit, not the picture.
- Where a dory keeps to is a table of twelve slots, not a hash: even dories east of the ship,
  odd ones west, in two columns of three rows, a gap of 8 world units to the sprite's reach
  (hull plus 13 units for bowsprit and stern) and between columns, and 18 units between rows.
  The gap holds the sway of 2.5 units. Only which way the bow points is hashed. The slots are
  checked for overlap against the real ship sprites, for all rigs, both mirrors, both zooms.
- A dory is lowered from, and hauled to, the farthest reach of the ship's sprite on its own
  side: half the hull plus the 13 units of bowsprit or stern, not the end of the hull.
- The box a frame must hold for a dory is its sprite box, plus the glow's reach and the sway.
- No part of a dory, its lantern's glow or its sway is ever outside the picture, at any window
  size (issue #280). A slot that would put any of it past an edge counts as blocked, as land
  does (record 0094), and the dory takes the nearest open spot it can row to: beside its ship,
  in practice on the inner side, and, when that has no room left, as far as six columns out and
  four rows up or down. The ship never moves for it, and the dory is still drawn wherever such
  water is in reach.

## Alternatives

- **Raising `FLEET_DORIES`.** More boats, more bytes, and the owner asked to keep it.
- **Scaling one sprite by the zoom.** The coarse zoom is the one that needed help; a scaled
  seven-pixel boat has no room for a sail and a lantern.
- **A hashed spot with a search for a free place.** It would depend on the other dories and
  the ships near, so a dory would jump when another one appeared.

## Consequences

- Two ships whose sprites are closer than a ship and its dories can still have their dories
  meet; only the dories of one ship are kept apart.
- A dory over land is left out and still counts as out, as before; its whole box is checked,
  not three rows of it.
- A ship close to a side edge, as the outer column of fishing slots is at 136 x 40, fishes all
  its dories on its inner side, where they can meet the dories and sprite of the ship in the
  next column. A test (`world/dory/edge_tests.rs`) walks every fishing, anchorage and pier
  slot, every rig, both headings and every moment of a trip with all twelve dories out, at
  136 x 40 at both zooms and in windows from 137 to 200 columns and 60 to 130 rows, and finds
  no dory pixel outside the picture and every dory drawn.
