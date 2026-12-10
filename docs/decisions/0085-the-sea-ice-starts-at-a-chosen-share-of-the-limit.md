# 0085. The sea ice starts at a chosen share of the limit, 75% unless set

Date: 2026-12-10
Status: accepted

## Context

The sea ice grew with every percent of the plan limit used, from nothing at 0% to full at 100%
(#282). Most of a working day sits well below the limit, so the harbour was half frozen while
nothing was wrong, and the ice said little about how close the limit really was. The user asked
to choose where it starts.

## Decision

- The settings file (record 0019) holds `ice_start`, a whole number of percent. A missing key,
  a value that is not a whole number, or one outside 0 to 99 reads as **75**. 100 is refused
  because the ice could then never form before the limit is hit.
- With start S and the followed window U percent used, the ice share out of 1000 is 0 while
  U <= S, 1000 at U >= 100, and `(U - S) * 1000 / (100 - S)`, rounded down, between them. A
  start of 0 is the earlier picture: U * 10.
- A plan limit that has been hit is full ice and unknown usage is none, whatever the start.
- The settings screen row steps by 5 from 0 to 95 and wraps like the other rows; a value from
  the file between steps moves to the next step in the direction pressed.

## Alternatives

- **A fixed start of 75%.** Simpler, but someone on a small plan who works near the limit all
  day wants the warning earlier, and the issue asks for a choice.
- **A start and an end.** Full ice before 100% would say the limit was reached when it was not.

## Consequences

With a high start each percent of usage is a large step of ice: at 90 one percent is a tenth of
the sea, at 99 the ice goes from none to full in one percent. A rise snaps at once and a fall
of a tenth or more thaws over four seconds (`world::scene`), so near the top of the range the
ice moves in visible steps rather than smoothly. A usage figure finer than whole percent would
be the reason to revisit this.
