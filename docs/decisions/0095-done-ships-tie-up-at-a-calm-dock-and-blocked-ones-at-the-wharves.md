# 0095. Done ships tie up at the calm dock and blocked ones at the wooden wharves

Date: 2026-12-10
Status: accepted

## Context

Done, anchored and limited ships lay in the anchorage, a ring of twelve slots round the island,
and only blocked ships used the pier. The owner saw two or three done ships hang above the
lighthouse island while the docks had room. The berths also stood 6 to 12 pixels off the docks,
so a ship did not read as tied up. Record 0040 numbers the slots and closes the gaps; this keeps
that and changes which ships go where.

## Decision

- Two docks, and neither takes the other's ships: the calm dock (`Area::Calm`, the gray
  breakwater south of the island) for done, anchored and limited ships, and the urgent dock
  (`Area::Pier`, the wooden wharves west and east of it) for blocked ones. A ship that does not
  fit its dock waits in the anchorage, which holds nothing else but new errors. `PIER` stays the
  table of every berth, `CALM` and `URGENT` are the two docks' own, in number order.
- The layout is told a rank beside each ship's area (`place_ranked`; `place` is rank 0 for
  all) and never sees a session. The caller sends 1 for a done ship and 0 for the rest. A rank
  is kept from the day a ship arrives at an area and never read again, so a visit that turns done
  into anchored moves nothing.
- At a full dock an arriving ship of higher rank takes the number of the seated ship of lower
  rank with the highest number, which goes to the anchorage to wait. A berth that frees goes to
  the best of the ships waiting for it and arriving at it, highest rank first, a waiting ship
  before an arriving one, then the highest anchorage number. Arrivals of one call are served in
  rank order. With nobody waiting 0040's rule closes the gap. A ship in Error is never moved for
  another.
- Each berth lies on the north side of its dock with the hull a pixel or two from it at both pixel
  multipliers, which fixes its waterline at 125.25 (calm) and 73.25 (wharf) units, not on a row of
  `ROWS`. `Slot.row` still says which row the walk keys count it in. "Within two pixels" means at
  most two pixels of water between hull and dock, because at the fine zoom a pixel is half the
  size and no waterline gives both zooms a gap of at most two pixels of distance.
- The anchor cable depends on lying in the anchorage, not on the state.

## Alternatives

- **Berths on the far side of a dock too.** The gap would be to the hull's top, which differs by
  rig, so no waterline suits every rig; and the rigging of a ship there stands over the ship
  behind it, and over the south row of the anchorage.
- **A berth at every 40 units of both docks.** Land at the inner end of each wharf, the band of
  open water that record 0039 keeps from every fishing slot at the outer end, and the labels
  leave three calm berths and two wooden ones. Labels go above the hull: below it there is no
  row between the hull and the rigging of the anchorage's south row, and the calm berths are
  placed so that no label starts under the lighthouse tower or the rigging above a wharf.
- **A mooring line.** The label of a berthed ship covers the dock under the hull.
- **Refreshing the rank every call.** A done ship that is seen and so anchored would be
  moved out for the next done one.

## Consequences

- The harbour has five berths, three calm and two urgent, where it had eight for blocked ships
  alone, so a third blocked ship waits in the anchorage.
- A departure moves the ship that takes the berth, and one more when the anchorage number it
  leaves is not the highest: the anchorage closes its own gap by 0040's rule.
- Moving a berth means choosing its waterline against both docks again at both zooms
  (`world/layout/tests/moor.rs`) and its label side against the labels' tests.
- The gallery's route entry indexes `PIER`, so its last indices moved with the table.
