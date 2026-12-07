# 0018. Ships past twelve stay in the view but are not drawn

Date: 2026-12-06
Status: accepted

## Context

R35 was first read as "never leave out a ship that works or needs the person", so 20
sessions drew 20 ships. The owner reversed it on 2026-12-06: at most 12 ships are drawn, a
hard cap, and a hidden Blocked or Error ship is still reached by Tab and shown in the panel.
The zone berths (8 pier, 12 anchorage, 12 fishing) stay per-zone limits beneath the cap.

## Decision

`Fleet::view` returns every live session in `FleetView::ships` and names the ones beyond the
cap in `FleetView::hidden` (ids). `model::cap::hidden_ids` chooses them: ships are ranked
Blocked and Error, then Working, then Done, then Anchored and Limited; the last ones are
dropped, the longest idle of a rank first (state start, or turn start for a working ship, so
the order does not change with every hook event), a tie dropping the earlier-started ship.
The composer leaves hidden ships out of the layout call, so they hold no berth and sail off
like an ended session; nothing else looks at `hidden` except the top bar, which says `+N
hidden`. Tab, the panel, Enter, `r`, notices and the R40 walk from a ship that is not drawn
work as they already did for a ship whose zone is full.

## Alternatives

- **Drop the hidden ships from `ships`.** Tab, the panel and notices would then need a second
  list of ships.
- **Rank Working ships by their latest event.** Twelve or more busy ships would swap places
  with every event and sail in and out.
- **Count the cap in drawn ships, after berths.** A ninth Blocked ship would then cost no
  seat, but the model would have to know the berths, which belong to the picture.

## Consequences

Anything that counts `view.ships` counts hidden ships too (the `K need you` count and the
`t/s` sum do, as R36 defines K by the attention queue). A zone that is full can still leave
fewer than twelve ships drawn: nine Blocked and four Working sessions draw eight Blocked ships
on the pier and three Working ones, eleven, while the top bar says `+1 hidden`, since `+N`
counts only the ships the cap leaves out, not one a full zone leaves out. With thirteen or
more Blocked sessions the cap hides the one waiting longest, which is the head of the
attention queue, so the default selection and the first Tab land on a ship that is not drawn;
the panel still names it. The ship being renamed is not kept drawn: if the cap hides it, the
open rename editor keeps its text and Enter saves to that session.
