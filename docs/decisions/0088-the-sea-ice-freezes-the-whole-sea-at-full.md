# 0088. The sea ice freezes the whole sea at full, closing on a rounded pool round the island

Date: 2026-12-10
Status: accepted

## Context

The sea ice closed in from the picture's four sea edges and stopped at fixed marks
(`MARKS` in `world/ice`), so that every anchorage and pier slot stayed in open water and the
harbour stayed readable. At full usage that left an open rectangle with rounded corners round
the island. The owner saw it and asked why it stopped in a square: the ice should freeze
everything (#284).

## Decision

- The rule that the harbour stays open is dropped. At a share of full every sea pixel that is
  not land is pack ice, at every window size and both zooms, the bay and the harbour works
  included.
- Between none and full, the open water is one pool: an ellipse centred on the island's
  camera centre, 5 wide to 2 tall (the island's body is 60 by 23 world units), with a ragged
  edge of 128 fixed stops round it, each straying up to 4 world units. The edge depends only
  on the bearing, so it never shimmers.
- The pool's radius falls in straight steps of the share: from the furthest corner of the sea
  at 0 to 80 world units (just clear of the island's coast) at 950, then to nothing at 1000,
  freezing the bay, pier and anchorage last. Below a radius of 48 the raggedness shrinks with
  it, so a larger share never opens a pixel.
- Ships, dories, labels and the selection marker are drawn over the ice as before; the ice
  layer is still cached and only rebuilt when the share shown changes.

## Alternatives

- **The rectangle with larger marks.** Still a rectangle, which is what the owner objected to.
- **A distance from the coast.** Hugs the island exactly, but needs a distance pass over the
  land mask for every view and every rebuild; the ellipse is a few multiplications per pixel
  and close enough to the island's shape.
- **An ellipse with the window's proportions.** Follows the sea edges evenly, but in a wide
  window it reaches the island's ends long before its middle; the island's own proportions
  keep an even ring of water round it.
- **The radius falling evenly to nothing.** The last sixth of the share would then only close
  water under the island's own outline, so the picture would stop changing near the top.

## Consequences

At high usage the harbour's ships sit in ice: their readability rests on the sprites and the
label shading drawn over the ice, not on open water. A wish to keep some water open again at
full would be a reason to revisit this, and would need a new record.
