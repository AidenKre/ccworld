# 0177. A working ship keeps to its own quadrant of the sea

Date: 2026-12-22
Status: accepted; supersedes the fishing part of 0040

## Context

Record 0040 keeps every area's numbers without a gap, so when a ship left the fishing grounds
the highest numbered one sailed across the scene into its number, and a ship that came back
took whatever number was free. The owner wants ships to stay in the same part of the sea.

## Decision

The fishing grounds are six quadrants of two slots, one for each side and row, and their
numbers may have gaps. A ship that starts work for the first time takes the lowest free number.
One that has worked before takes its own slot if free, else one of its quadrant, else one of
the nearest quadrant with room, by the distance between quadrant middles in the 136 x 40 table,
ties to the lower numbered; the quadrant it gets is then its own. The layout remembers this
while the session is in the view and forgets it when it is gone. The docks and the anchorage
close their gaps as 0040 says.

## Alternatives

- **Keep the gaps closed, and only choose a returning ship's number by quadrant.** A ship that
  left would still make another sail into its place.
- **Hold a stopped ship's slot open for it.** Newcomers would be pushed round the island while
  slots lay empty, and with twelve ships some could find no room.
- **Measure nearness in the view's own positions.** A resize would change which quadrant is
  nearest.
- **Save the quadrants over a restart.** Not asked for.

## Consequences

- No working ship moves because of another.
- The ships at sea may lie unevenly round the island after some have left.
- A session hidden by the cap of twelve is not in the view's ships that are placed, so it is
  forgotten, and counts as new if it comes back.
