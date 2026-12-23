# 0176. A name runs into the free cells right of its slot

Date: 2026-12-22
Status: accepted

## Context

A label was held to the width of its berth's slot, or `FREE_CELLS` (18) at sea, and a display
name to 24 cells before that, so names were cut with `…` beside empty water.

## Decision

- A display name may be 40 cells (`model::names::MAX_NAME`), in the labels, the panel, the
  rename editor and the file of renames.
- A label's first cell, its row and whether it is one line or two still come from its own
  anchor and slot alone. Only the cut of the name depends on what is round it.
- A name past its slot (`ui::labels::widen`) runs to one empty cell before the next label's
  first cell on that row (a ship's first or second line, or the keeper's label), to the grid's
  edge or to a cell of the selection marker. It does not run over the words of a label that
  starts left of it and passes its slot.
- Inside its slot a name is cut as record 0096 says, and labels that lie over each other are
  still drawn over each other.
- This replaces record 0096's cut of a gray dock label to 9 cells where more cells are free.

## Consequences

The room is worked out for each frame's plan from the other labels' own slot widths, never
from how far their names run, so it needs no order and no second pass. A label whose room
changes makes the frame write all of its text rather than the one label.
