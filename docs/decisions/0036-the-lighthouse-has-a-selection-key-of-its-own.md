# 0036. The lighthouse is selected by a key of its own, not by the walk

Date: 2026-12-07
Status: accepted; that a walk key never ends on the lighthouse is superseded by 0041
Superseded in part by 0064: `o` selects the lighthouse and `L` is not used; Enter there is the only way to open the keeper.

## Context

The lighthouse is how the keeper is reached, so it must be selectable. `h j k l` and the
arrows move between ships, and the requirement on them says that with one ship or none they
change nothing, and fixes where each goes in a given layout of three. The lighthouse stands in
the middle of the picture, with ships on every side.

## Decision

`L` selects the lighthouse and, pressed again, goes back to the ship that was selected. A walk
key never ends on the lighthouse; from it, one walks to a ship as if a ship stood at the lamp.
Selecting it opens nothing; Enter there and `o` anywhere open the keeper.

## Alternatives

- **One more point of the walk**, or a step on to it from the nearest ship only. Either breaks
  the requirement: the one ship there is would no longer stay selected.
- **A stop in the `Tab` queue.** `Tab` is for sessions that need the person.
- **Only `o`, no selection.** The lighthouse could not be picked like a thing in the harbour.

## Consequences

Two keys concern the keeper, and the help line names both. A mouse, if one is ever read, can
select the lighthouse without changing any key.
