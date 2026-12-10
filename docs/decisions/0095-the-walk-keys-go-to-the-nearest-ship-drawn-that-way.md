# 0095. The walk keys go to the nearest ship drawn that way

Date: 2026-12-10
Status: accepted; supersedes 0041 and the parts of 0064 that keep its grid

## Context

Under 0041 the walk keys moved over a grid of slot rows (`Slot.row`), going round at the
edges, with a goal column kept for `j` and `k`. The owner found the cursor unintuitive: Up
sometimes skipped the closest ship above. A throwaway harness composed 300 harbours (40 fleets
of working, blocked, done and anchored ships, some with ships under way, at six window sizes
from 136 x 40 to 400 x 120) and judged each of the 10,488 single key presses on the spots
where the ships are drawn. Under the grid:

- 3,461 presses (33%) ended on a ship drawn the other way: 3,002 by going round an edge, 459
  where the grid's row said one way and the picture the other. In a big window the fishing
  rows are drawn up to 160 pixels from the row they count as, and a ship under way counts at
  the slot it is sailing to.
- 1,882 (18%) passed over a ship within 45 degrees of the key at most 0.8 times as far away.
  The common case: Down from a working ship goes to a blocked ship of the row between, far
  across the picture, not to the working ship straight below it (83 pixels against 56 at
  136 x 40, 233 against 167 at 272 x 80).
- 345 did nothing while a ship lay that way.

## Decision

The walk keys move over the ships where the last frame drew them (`Composer::positions`). A
key goes to the ship that lies that way with the least distance along the key plus distance
across it, taking first the ships that lie more that way than sideways (within 45 degrees),
and the others only when there is none. With nothing that way the key comes round from the far
edge, as the owner asked on trying the rule: the ship is taken to stand one pixel behind the
rearmost ship, and of all the others the least distance along plus across wins, so Left at the
west edge lands on an eastern ship near its height and Down at the bottom on a top ship near
its column. With two ships or more every key moves, in corners too; where all ships share one
row, Up and Down come round onto the row itself and go to the nearest ship on it (and likewise
Left and Right in one column), so the key does something rather than nothing. A key pressed straight after the opposite key goes back to the ship that key
left, so a run of keys is retraced by the opposite keys in reverse order. Any other key and any
other change of the selection ends the run. The lighthouse stays off the walk, and a key from
it still only goes back to the ship that was selected (0064, 0086). A selected ship that is not
in the picture is walked from its slot, else from the last slot of its area.

## Alternatives

Measured on the same presses (against the key / passing over a much nearer ship / more than
63 degrees off the key / not undone by the opposite key / ships some start cannot reach):

- **The grid of 0041**: 3,461 / 1,882 / 1,231 / 0 / 0.
- **The same rule without going round**: 0 / 190 / 1,036 / 0 / 0, but a key at an edge or
  in a corner does nothing; the owner wants it to come round.
- **Nearest by straight-line distance within 45 degrees**: 0 / 0 / 1,036 / 0 / 0, but in 105
  presses it takes a diagonal ship over one almost straight on and a quarter further away,
  such as the next pier berth down instead of the one level with it.
- **Along plus twice across (the usual focus rule of desktop toolkits)**: 0 / 518 / 1,017 / 0
  / 62: it holds to the line so hard it passes over near ships and leaves some unreachable.
- **A 60-degree cone with along plus across**: 0 / 8 / 953 / 0 / 0, but 1,101 presses land
  between 45 and 60 degrees off the key, which reads as sideways.
- **Rows grouped by drawn height**: 0 / 1,505 / 1,528 / 1,294 / 0, and 1,064 keys that do
  nothing while a ship lies within 45 degrees.
- **The same rule with no way back**: 2,612 presses not undone by the opposite key.

The chosen rule, with going round, scores 2,160 / 190 / 1,036 / 0 / 0: every one of the
2,160 is a press with nothing that way, coming round. Without going round it scored 0 there,
and the owner chose going round. The 190 are almost all one case: the next
pier berth level with the ship (67 pixels) over a staggered one below it (53 pixels, 28 down).

## Consequences

- A key always moves the way it points, and if any ship lies that way some key reaches it;
  every ship can be reached from every other.
- A key at the edge of the harbour comes round to the far side, and the opposite key straight
  after goes back. Holding a key cycles round the harbour.
- About one press in ten goes more sideways than the key, when nothing lies within 45
  degrees: Up from the top ship of a column goes to the nearest ship higher up, however far
  across. A dead key there was the alternative, and it left ships unreachable.
- The way back is state the picture does not show: `j` after `k` goes back where `k` came
  from even when another ship lies nearer below. It lasts only while walk keys follow one
  another.
- Ships under way are walked where they are seen, so a key pressed while ships move can pick
  differently a moment later. The rule knows nothing of slots, rows or areas, so a new layout
  of the berths needs no change to it.
