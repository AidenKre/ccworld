# 0095. The walk keys go to the nearest ship drawn that way

Date: 2026-12-10
Status: accepted; supersedes 0041 and the parts of 0064 that keep its grid

## Context

Under 0041 the walk keys moved over a grid of slot rows (`Slot.row`), going round at the
edges, with a goal column kept for `j` and `k`. The owner found the cursor unintuitive: Up
sometimes skipped the closest ship above. A throwaway harness composed 300 harbours (fleets
of working, blocked, done and anchored ships, some under way, at six window sizes from
136 x 40 to 400 x 120) and judged 10,488 single key presses on the spots where the ships are
drawn. Under the grid 3,461 (33%) ended on a ship drawn the other way, 1,882 (18%) passed over
a ship within 45 degrees of the key at most 0.8 times as far away, and 345 did nothing while a
ship lay that way. That harness was not kept, so these figures cannot be reproduced.

## Decision

The walk keys move over the ships where the last frame drew them (`Composer::positions`). A
ship lies the way of a key when it is further along it and at most twice as far across as
along (about 63 degrees; `grid::ACROSS_PER_ALONG`). Of those ships the key takes the least
distance along plus across, the ones within 45 degrees first. With none that way the key comes
round from the far edge: the selected ship is taken to stand one pixel behind the rearmost
ship, and of all the others the least distance along plus across wins. With two ships or more
every key moves.

Every press is judged only from where the ships are drawn at that moment; no earlier key is
remembered. The lighthouse stays off the walk: no key ends on it (0064, 0086). A key pressed while it is
selected goes by the same rule from where the lighthouse is drawn (`Composer::lighthouse`), to
a ship that way, coming round when there is none; `L` again goes back to the ship that was
selected. The owner decided this on 2026-12-10, in place of 0064's step that only went back:
"I want the cursor to move where you press, not back to the previously selected ship". With no
ship in the picture the lighthouse stays selected. A selected ship that is not in the picture is walked from its
slot, else from the last slot of its area.

A way back (a key pressed straight after the opposite key returned to the ship that key left,
if it still lay that way) was built and removed after the owner tried it. In a window of 167
x 54 a working ship lay east, an idle one south of the island, down and to the left of it,
and another idle one north of the island. `j` from east went south. `l` from south went east,
and `h` then went south again, because it undid the `l`, though the rule says north. `k` from
there went east, undoing the older `j`, though the north ship lay almost straight above. The
runs stacked, so the same key from the same ship went to different ships, and nothing on the
screen said why.

## Alternatives

Measured on 10,400 presses over 300 harbours at rest (75 fleets of 2 to 12 ships at 136 x 40,
204 x 60, 272 x 80 and 400 x 120), as: ended on a ship drawn the other way / passed over a
much nearer ship / ahead but more than 63 degrees off the key.

- **The chosen rule**: 3,074 / 96 / 70. Every one of the 3,074 is a press with nothing that
  way, coming round.
- **Any ship at all that lies further along, however far across**: 2,256 / 96 / 959. In a wide
  window `k` went 355 pixels west for a ship 33 pixels higher. The owner: only take a ship if
  it is reasonably in that direction.
- **A limit of three or four times across**: 2,777 / 96 / 413 and 2,617 / 96 / 594. Fewer
  presses come round in a small window; a big one takes many more near-sideways ships.
- **No coming round**: 0 / 96 / 959, but keys at an edge do nothing; the owner wants them to
  come round.
- **Nearest by straight-line distance within 45 degrees** (no coming round): 0 / 0 / 941, but
  it takes a diagonal ship over one almost straight on and a little further away.
- **Along plus twice across**, the usual focus rule of desktop toolkits (no coming round):
  0 / 450 / 1,243.
- **One 60-degree cone** (no coming round): 0 / 8 / 902, but a ship up to 60 degrees off then
  competes evenly with one straight ahead: 965 presses end between 45 and 60 degrees, against
  226 under the chosen rule.
- **A way back along the run**: presses are undone by the opposite key, 2,510 more of them
  than without one, but a key then depends on what was pressed before it (above).

The grid of 0041 and a rule grouping ships into rows by drawn height were not measured on
this second set.

## Consequences

- A key moves the way it points when a ship lies that way. When none does it moves the other
  way, round the harbour: 3,164 of the 10,400 presses. In 892 of those a ship is further along
  the key but too far across, and in 70 coming round, which weighs distance alone, still lands
  on such a ship.
- About 3% of presses (308) go to a ship between 45 and 63 degrees off the key.
- The opposite key does not always bring you back. Measured on every filling at rest of 2
  to 12 ships (431 fillings, ships at their slots) at 136 x 40, 167 x 54, 204 x 60, 272 x 80
  and 400 x 120: 18,728 of 77,340 presses (24%; 23% to 27% by size) were not undone by the
  opposite key, 13,376 of them after a press that found a ship its way and 5,352 after one
  that came round.
- A press from a given ship over a given picture always goes to the same ship.
- Every ship was reachable from every ship and from the lighthouse in all the harbours
  measured and tested. This is not proven for any set of spots.
- Ships under way are walked where they are seen, so a key pressed while ships move can pick
  differently a moment later. The rule knows nothing of slots, rows or areas, so a new layout
  of the berths needs no change to it.
