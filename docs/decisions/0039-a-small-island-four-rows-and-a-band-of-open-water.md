# 0039. A small island, four slot rows and a band of open water

Date: 2026-12-08
Status: accepted; 0175 moves the south fishing slots off their row's line

## Context

A stopped ship and a working one could lie 20 world units apart with hulls up to 34 units
long, so from a distance it was hard to tell which ship was doing what. Fishing slots sat on
many slightly different heights, which leaves a keyboard grid nothing to walk.

## Decision

- The home island is the old one scaled to 3/4 about the lighthouse, which does not move.
- Every slot lies on one of four rows (`layout::ROWS`). The anchorage takes the north and
  south rows, the berths the two middle ones, and fishing grounds lie west and east.
- No berth or anchorage slot is within 64 units of a fishing slot.
- Labels keep off ships. A plain label shrinks to the name before it covers one. A blocked or
  errored label never gives up what it says to stay clear: it first slides along its hull, and
  these are placed from the middle of the screen outward so each outer one slides to open sea.
  The label of a ship under way slides and covers in the same way: it passes hulls it cannot
  keep off, and only until it arrives.

## Alternatives

- **Only moving the fishing slots out.** The screen is no wider, so the island had to give up
  room.
- **More rows.** A ship and its label need 54 units, and five rows do not fit.
- **Shrinking every label alike.** A blocked ship would lose what it waits for.
- **Spreading the berths further apart.** The outer berths would come within 64 units of the
  fishing grounds.

## Consequences

Rows are closer than before, so a label has fewer free text rows. With many ships waiting,
a waiting duration or reset time may be dropped from a label that is neither blocked nor
errored, and a blocked label may still cover a hull when no clear spot is left. A new slot
goes on one of the four rows and keeps the 64 unit band. Anything that stands on the island
moves with it.
