# 0168. A large window paints the sea on the frame that turns the step

Date: 2026-12-17
Status: accepted

## Context

Every sea step, 3.9 s apart, repaints the whole sea. Painting it 300 ms ahead
(`SEA_LEAD_MS`) kept the frame that turns the step under its budget at 408 x 120. The price
is two whole-canvas passes that exist only for the split: the ahead frame puts back every
block of the base after the scratch paint, and the frame that turns the step unpacks the
sea into the canvas again. At 680 x 200 a measured step costs about 8.7 ms in the scene
alone with the lead and about 7.0 ms without (1.4 to 1.5 ms of it these two passes), and
both frames of a step are already longer than a frame there.

## Decision

A picture of up to `FULL_DENSITY_CELLS` (86,400) cells keeps the lead of 300 ms; a larger one
has none. Without a lead, the frame that turns the step paints the sea, lays the ice and the
statics on it and rebases the base in one go, as it already does for any frame that paints
and builds together. The frames are the same pixel for pixel.

## Alternatives

No lead at every size breaks the 408 x 120 frame budget for the step it was made for. A
lead that also skips the unpack on the turning frame would need a second copy of the sea.

## Consequences

Above 86,400 cells the longest tick of a step becomes one tick instead of two shorter ones:
about 1.6 times the longest scene tick of before. The tick p99 there fails the budget of
CONSTRAINTS.md already, and the figure measured for the sizes up to 408 x 120 does not
change.
