# 0066. The selection brackets are thin neon orange and centred on the hull

Date: 2026-12-09
Status: accepted

## Context

Record 0048 made the selection four thick amber brackets with a dark edge, centred on what
the ship draws. The owner liked the shape ("the cursor looks good") and asked for two
changes after a design review chose thin lantern-orange corners that step inward through
three colour phases: the dim phase was too dark and read as brown, and the brackets sat
off-centre. The cause of the second was the bowsprit, jib and rope to the bow, which reach
2 to 5 pixels past the hull at the bow and dragged the box (the sprite's painted bounds)
that way.

## Decision

- **Thin, without an edge.** Each bracket is one picture pixel across per zoom step, with
  gaps of 3 across and 2 down, arms of 5 and 4 (at most a third of a side). The dark edge is
  gone: no border feeling, and nothing hides the sea or ice beside the bars.
- **Three phases a second, in whole 200 ms frames.** Frame 0 flares, frames 1 and 2 are at
  rest, frames 3 and 4 step one pixel (per zoom step) towards the ship. The blink is carried
  by the step and the mild change of colour, never by dropping towards dark.
- **Every phase is a saturated neon orange**: flare (255, 180, 30), at rest (255, 145, 0),
  stepped in (255, 110, 0). Full red, no blue to speak of, and the deepest colour is more than
  70% as bright as the brightest by `2r + 5g + b`, so it never reads as brown (0048's dim,
  (120, 50, 0), was a third of its lit colour).
- **Centred on the hull.** `DrawnShip::body` is the box of the hull's columns (the two rows
  at the water) from the highest painted pixel in them down to the waterline: the hull and
  the masts over it. The bowsprit, jib and bow rope, and the pennant's reach, are outside it.
  Its middle across is the hull's middle exactly, for every rig, both facings and both zooms.
  The bow tip pokes out through the gap of the right-hand (or left-hand) bracket; no bracket
  pixel lies on a pixel of the ship in any phase.
- **A cold ship** keeps its block of ice (record 0047) inside the brackets, centred on the
  block: the box is the crystal's reach joined to the hull's. The block wraps the bow tip, so
  its middle lies a little towards the bow of the hull's. Forcing the hull's middle on it
  (tried) left the brackets a hand's width off on the stern side of a block that is plainly
  the thing to be seen, so the ice is its own centre.
- **Reserved cells** are those either position of a bracket touches, so no label moves as
  the brackets blink.
- **The lighthouse** uses the same brackets round its tower box.

Everything else of 0048 stands: painted in pixels, labels keep clear of the bracket cells,
no `Tone::Pick`.

## Alternatives

- **Keep the dark edge.** It made the thin bars read as a frame again and was the "border
  feeling" the owner wanted rid of.
- **Dim to a dark orange.** Hides the selection on ice and reads as brown.
- **Enclose the whole sprite and centre on its middle.** What 0048 did; off-centre by the
  length of the bow tip.

## Consequences

The marker's look is set by constants in `ui/marker.rs` and the body by `fleet_draw.rs`;
changing either needs the pins of the gallery entries with a selection re-pinned. A ship's
bow tip may stand outside the brackets by up to its own length.
