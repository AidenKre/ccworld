# 0083. The anchorage fills from the second slot out

Date: 2026-12-10
Status: accepted; supersedes the anchorage's order within a quarter of 0040

## Context

0040 numbers each area round the island in turn, with the slot nearest the middle first in
each quarter. The anchorage has two rows, north and south, of six slots 41 units apart, so its
first four ships took the two middle slots of each row: two pairs of hulls side by side with
the rest of both rows empty water. The owner saw this as ships not spreading out (issue 279).

## Decision

The anchorage still goes round the island in turn, but within each quarter it takes the
second slot out from the middle first, then the outer one, then the inner one: x 198 and 75,
then 238 and 34, then 157 and 116. Up to four ships at anchor have at least one empty slot
between any two of one row, and the four lie the same distance either side of the island's
middle.

The turn now starts in the east (north-east, south-west, north-west, south-east), as the
fishing grounds' does, because the harbour's mouth faces east. Every voyage lasts at most 5 s,
so a longer route is sailed faster: from the north-west slot at x 75 a ship sailed 325 units
from the first berth and 238 out to the first fishing slot, and jumped 9 pixels a frame in the
gallery's `ship-voyage` story, where 8 is the most it allows. From x 198 those legs are 218
and 120 units.

## Alternatives

- Every other slot of a row first (x 34, 116, 198 in one row and 75, 157, 238 in the other):
  six ships before any are neighbours, but two of them lie on one side of the middle and the
  picture leans; with four ships it leaves a lone ship at a row's end.
- The same order starting in the north-west, as 0040 did: the first ship at anchor sails the
  longest way to and from the harbour mouth, at a speed the gallery's voyage story rejects.
- Outer slots first (x 34 and 238): as far apart as can be, but the first ships lie at the
  edge of the anchorage, furthest from the lighthouse, and the fifth and sixth ships then sit
  between them on both sides.
- Inner slots for the fifth to eighth ships: each would have a neighbour on both sides; the
  outer slots have one.

## Consequences

- The fifth to eighth ships each lie beside one of the first four, the ninth to twelfth fill
  the middle. With two slots of every row's six taken at x 75 and 198, no free slot is clear of
  a neighbour, so this is the best that keeps the first four apart.
- Which slots exist, the moving rule and the other areas are unchanged. The pier has the same
  fault (its first and third berths lie side by side on the south wharf) and is left for a
  change of its own.
