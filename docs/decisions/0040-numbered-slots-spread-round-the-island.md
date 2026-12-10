# 0040. Numbered slots, spread round the island

Date: 2026-12-08
Status: accepted; the order of the anchorage within a quarter is superseded by 0083

## Decision

Every area (fishing grounds, anchorage, pier) has numbered slots, and the n ships in it hold
numbers 0 to n-1. The order of the `FISHING`, `ANCHORAGE` and `PIER` tables is the numbering.

One call of `Layout::place` does, in this order:

1. Ships gone, or gone to another area, give up their numbers.
2. New, moved and waiting ships take the lowest free numbers, in the order the view lists them.
3. While a gap remains, the ship with the highest number moves into the lowest gap.

So no ship moves twice, an arrival takes a freed spot before anyone has to move, and a ship that
stays in its area moves only for a departure that no arrival made up for: one ship for each.
A ship in Error stays in its area and is numbered like any other.

Successive numbers go round the island in turn, so a number and the next lie on opposite sides,
west and east, north and south; within a quarter the slot nearest the middle comes first.
Anchorage and pier start in the west. The fishing grounds start in the east, where the harbour's
mouth is, so the first ship at sea has the shorter sail in when it stops.

## Why

The owner wants the ships spread evenly round the island with no gaps, and few of them moving.
A slot picked from a hash of the id left a few ships scattered. Numbering a row at a time and
moving everyone behind a departed ship up one, tried first, bunched a few ships in one row and
sailed a whole queue for one departure.

## Consequences

- Where the slots do not allow an even split the last numbers lean one way: the pier has three
  berths west and five east, so its eighth ship leaves them two apart; the fishing grounds have
  eight slots north and four south, so the tenth to twelfth ships
  at sea are all north.
- The one ship that moves may cross the whole scene, round the island.
- Ships at sea no longer keep a spot for as long as they stay out.
- The numbers are not saved: after a restart ships are numbered in the order the first view
  lists them.
