# 0040. Stopped ships queue for numbered berths

Date: 2026-12-08
Status: accepted

## Decision

The pier and the anchorage are queues. The order of the `PIER` and `ANCHORAGE` tables is the
numbering, best berth first, and the n ships of an area always hold numbers 0 to n-1: when one
leaves, those behind move up in order, and a newcomer joins the back. A ship in Error stays in
the queue it was in and moves like any other. Fishing slots stay sticky.

Numbers run a row at a time, the row nearer the island's middle first (the breakwater before
the wharves, the north anchorage before the south), and within a row from the middle outward:
the inner berths, then east, then west.

## Why

The owner wants the stopped ships in the best places, with no gaps. A slot picked from a hash
of the id and kept left a few ships scattered into far corners.

A departure moves every ship behind it, so consecutive numbers should be a short sail apart.
Sea route lengths, in world units, summed over a full area when the ship at number 0 leaves:

| Order | Anchorage | Pier |
|---|---|---|
| strictly nearest the middle first, which alternates rows | 2125 | 1120 |
| a row at a time, alternating sides of the middle | 1486 | 853 |
| a row at a time, inner then east then west (chosen) | 843 | 483 |

The cost is that a few later numbers are farther out than a berth numbered after them.

## Consequences

- Stopped ships move more often. Moving them is left to the voyage code: at most three routes
  are planned a frame, so a full queue is all under way within four frames, and ships under way
  may cross or pass over each other.
- With one to three ships stopped, they stand in the middle and east of it, not symmetrically.
- The queue is not saved: after a restart ships take numbers in the order the first view
  lists them.
