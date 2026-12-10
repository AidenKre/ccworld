# 0048. The selection is four blinking brackets centred on the ship

Date: 2026-12-08
Status: superseded by 0066

## Context

The owner found the corner marks hard to see and missing on some ships. A first rework drew
a bright pulsing frame round the whole ship, dories and smoke included. The owner disliked it:
"I liked the old design better, just wish it was more vibrant, 'blinked' more noticeably, and
centered on the ships better visually." The old marks were four pieces of text, `┌─` and its
three turns, in cells of the label grid.

## Decision

The old shape stays: four amber corner brackets, one at each corner of the selected ship (or
the lighthouse), and nothing else. What changed is how they are made and drawn.

- **Painted in pixels** on the picture (`ui/marker.rs`), not written as text. A label cell is
  `2k` by `4k` pixels, so a text mark can be placed only to a cell: up to 2 pixels off centre
  at the fine zoom. A painted bar is placed to the pixel.
- **Centred on what is drawn of the ship.** The box is `DrawnShip::body`: the opaque pixels of
  the hull, masts and sails at rest (no bob), from the sprite that was pasted (mirrored or
  frosted as drawn). It leaves out the shadow, reflection, wake, glow, flag, ice collar and
  dories, and the sprite's own empty margin, which is uneven when the ship is mirrored. The
  one addition is the block of ice crystal of a ship whose cache is going cold (record 0047):
  it stands out past the hull, so the box also holds the grown crystal from the first of it,
  and the brackets enclose the ice at every stage instead of cutting through its points. The
  brackets sit at the box grown by `2k + 2k` across and `k + 2k` down, so their middle is the
  ship's middle exactly; only a side held off the bar or panel moves it.
- **Vivid.** The bars are `2k` thick, in a saturated amber (255, 204, 0) over a one-pixel
  dark edge, so they read on pale ice as well as on dark water. The old colour (255, 196, 92)
  was the same as the label text it sat among.
- **Blinking in whole frames.** The loop runs at 5 frames a second, so a phase is a whole
  number of frames: lit for 3 frames, dim for 2 (a deep orange, (120, 50, 0), under a third
  of the lit brightness), a cycle of 1 s. That is the rate of a text cursor: slow enough to
  follow from across a room, quick enough to catch the eye. It is dim and not dark, so a
  single frame still shows where the selection is, and lit longer than dim, so a frame taken
  at random mostly shows the vivid colour.
- **No text over it.** The label cells the bars and their edge touch are reserved in the text
  grid (`TextGrid::reserve`) before any label is placed, as the old text marks took theirs, so
  no label covers a bracket. A reserved cell draws nothing and is never written over.
- The `Tone::Pick` name colour and the label re-placement of the frame are gone; labels are
  placed as they were before the frame.

## Why the ring was dropped

A ring round everything (dories, smoke, ice) was big, off-centre whenever a dory was out, and
needed its own label rules, a larger reservation and a dark band to read. The owner wanted the
small marker back. The extent of everything a ship draws (`world/extent.rs::ship_reach`) is
kept, with its tests, for the dory work that is built on it; the marker does not use it.

## Cost

Measured with the full fleet at the plan limit, settled, over 50 ticks
(`bench/tests.rs`). The marker recolours its bars at two of every five ticks, a few dozen cells;
the numbers are in the pull request. The budgets (10% of the cells, 40,000 bytes) hold.

## Alternatives

- **Keep text glyphs and centre by cell.** Cannot be centred to a pixel at the fine zoom.
- **A fade.** The loop is 5 frames a second; a fade is 5 steps a second of changed cells.
- **Dark off phase.** Hides the selection for 400 ms every second.
