# 0143. A layer keeps what it covers, not the size of the picture

Date: 2026-12-13
Status: accepted

## Context

The footprint budget is under 15 MB at every window size, and a window of 408 x 120 cells held
22 to 26 MB. The picture is `8 x cells` pixels, and four structures were kept at the size of the
picture although what they hold does not grow with it: the static layer (land, harbour, things)
as `Option<Rgb>` a pixel, 4 B; the sea ice the same; the land mask, 3 B a pixel; and the
octant encoder, 44 B a cell. At 408 x 120 (391,680 pixels) the land covers 3,738 of them
(1%, and the island keeps its size in a bigger window), the ice has four colours in 18,000
runs at full ice, and the mask holds about 1,800 land pixels. Live heap with `bench --live`
(`heap`, about 18 s in) was 14.59 MB.

## Decision

- A layer of opaque pixels over the picture is a `Layer` (`world/layer.rs`): runs of one colour
  per row. `Canvas::lay` writes it run by run and equals `Canvas::paste` of the same pixels.
  The static layer and the ice layer are `Layer`s.
- `LandMask` keeps the land as stretches of one landmass per row, found by binary search.
- The encoder keeps 24 B of pixels and 7 B of drawing a cell; the drawing is the pattern index,
  and two patterns that share a glyph are one drawing.

Live heap at 408 x 120 fell 14.59 to 13.00 (layers), 11.43 (mask) and 10.79 MB (encoder).

## Alternatives

- A bit mask of coverage plus dense colours: 1 B a pixel for the bit mask alone, and the ice
  covers most of the sea, so 3 B a covered pixel. Runs are 12 B each and the ice has about one
  run in 20 pixels.
- A byte of palette index a pixel for the ice: still 1 B a pixel, 392 KB at 408 x 120 against
  about 220 KB of runs, and grows with the window.
- A hash of each cell's pixels in the encoder (8 B): not exact, so a collision would leave a
  stale cell. Not taken; the output must be identical.
- The encoder key as three words: 6% more instructions than 24 bytes; the compare of eight
  `Rgb` values: 10% more.

## Consequences

Memory of these layers is the size of what they cover. A layer that covers most of a huge
picture with many colours (ice at 4000 x 1000) is still about 12 MB of runs: revisit with a
palette or a row-wise rule if that size matters. The mask answers with a binary search, which
the ice build (five queries a pixel) pays; measured at +0.9% instructions of `bench --frames
200`. The encoder costs +1.5% instructions for the 24-byte key.
