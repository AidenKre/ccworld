# 0175. Fishing ships keep twenty units of water from every islet

Date: 2026-12-22
Status: accepted; changes in part the slot rows of 0039 and the spread rule of 0058 and 0084

## Context

`route::open_at` asks only that a hull touches no land, so some fishing slots lay just above
an islet: at 136 x 40 the two outer slots of the south row had about 8 and 14 units of water,
and in bigger windows other south slots passed as close. Such a ship reads as moored to the
islet.

## Decision

Every fishing slot, at every size, keeps `layout::ISLET_WATER` (20 world units) between the
hull of the longest rig and the coast of every islet, measured by `geo::clear_of_islets`
against the furthest the coast can wobble. `spread_slots` asks it beside `open_at`, so an
islet shortens a group's move as land does.

The four fishing slots of the south row lie at `SOUTH_FISHING` (160) at 136 x 40, 13 units
north of their row's line, and keep `ROWS[3]` as their row, so the walk keys visit the same
line. A window with more sea below moves them down towards the line and beyond it, as 0084
moves the row, wherever the islets leave room.

## Alternatives

- **Move only the two slots that lie too close at 136 x 40.** The two beside them pass over
  the islets as a window widens without growing taller, so both columns of a side would stop
  short of the edge in every such window.
- **Move the slots sideways.** There is no room: the outer column is near the edge of the
  picture and the inner one near the anchorage's band of open water.
- **Move the islets.** It changes the scenery, and a slot would still have to be checked.
- **Measure to the four islets by name.** `clear_of_islets` reads `ISLETS`, so an islet added
  there is kept clear of too.

## Consequences

- At 136 x 40 the south fishing ships lie 13 units higher than the berths and anchorage of
  their row.
- At some sizes an islet holds a south group higher or further in than 0084 would put it.
- A new islet shortens moves round it; a slot's place at 136 x 40 must be clear of it, which
  the layout tests check.
