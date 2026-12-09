# 0048. The selection is a pulsing frame round the whole ship

Date: 2026-12-08
Status: accepted

## Decision

The selected ship, or the lighthouse, is marked by a frame drawn on the picture, not by text
cells. It replaces the corner brackets; there is no second marker.

- The frame is the ring of label cells one cell outside the ship's extent (`world/extent.rs`):
  the sprite with room for bob, shadow, reflection, ice collar and the fire's smoke, and every
  dory at its resting spot with room to drift. `ship_reach` takes extra boxes, which is where
  a cover of ice that reaches past the sprite is added.
- The ring is held inside the picture: the columns, below the top bar and the keeper's answer,
  above the panel. A side that would leave is held on the limit, so the frame is whole.
- Its cells are reserved in the text grid before any label is placed. A reserved cell is taken,
  draws nothing and is never written over, so no label, bar or panel cuts the frame; a label
  that cannot find another place is cut instead.
- Each side is a line `k` pixels thick (`k` the zoom) in the inner terminal cell of the ring,
  over a dark edge covering the ring cells, so it reads on pale ice and on dark water.
- The line pulses through four amber levels and back, one step every 800 ms (a cycle of 4.8
  s). Only the line's cells change between steps.
- A label the frame displaced (one that found a near row before the ring's cells were reserved
  and finds none after) may take a row up to three rows past the near ones, only where it
  covers no ship; with none it is left out as before. Every other label is placed exactly as
  it would be with no selection.
- The selected label's name is drawn in the `Pick` tone, in the frame's colour.

## Why

The owner found the corner marks hard to see, and missing on some ships. They were two cells of
text at the hull's top and waterline, did not reach dories, and could be cut by labels and bars.

## Cost

Measured with the full fleet at the plan limit, settled, over 50 ticks (`bench/tests.rs`). With
one ship selected: 272 x 80 adds about 33 cells and 400 to 600 bytes a tick to a mean of 1,342
cells and 38,276 bytes (6.4% of the cells; the budgets are 10% and 40,000 bytes); 136 x 40 adds
about 18 cells and 370 bytes to 427 cells and 13,264 bytes. A step every four ticks keeps it
there: a step every tick would recolour the whole ring each time.

## Alternatives

- **Text box-drawing for the whole frame.** One cell thick and cut by anything; no dark edge.
- **A step every tick.** Smoother, and several times the bytes.
- **A glow outside the line.** Cells that change with the pulse would double.

## Consequences

- The flare of a ship that has just caught fire is not part of the extent: it fades within
  four seconds and is not a mark of state.
- `corners` and the `selection-corners` gallery entry are gone; `selection-clearance` shows the
  reserved cells and `frame-selection` the frame itself.
