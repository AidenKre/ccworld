# 0211. Outside kitty and Ghostty octants are sent as quadrants

Date: 2026-12-24
Status: accepted

## Context
The pictures are octants (U+1CD00, Unicode 16). kitty and Ghostty draw them themselves. Elsewhere
they come from a font that rarely has them, and a released WezTerm, iTerm2, Alacritty and Windows
Terminal were not found to draw them. A program cannot ask a terminal which glyphs its font has.
Quadrant and half blocks (U+2580 to U+259F) are drawn by most terminals or present in monospace
fonts.

## Decision
Where the environment does not name kitty or Ghostty, each octant in a frame's bytes is replaced
by the nearest quadrant glyph just before the write. `CCWORLD_BLOCKS` (`octants`, `quadrants`)
overrides. The app, its frames and the gallery's pinned pictures know nothing of it.

## Alternatives
- A second encoder in the app that splits 2 x 2 samples into two colours: better colour choice,
  but a second set of tables, pins and benchmarks. Worth it if quadrant pictures are used much.
- A field in `Caps` read by the diff: the same result, with every caller of `Caps` changed.
- Probing glyph width: a missing glyph is one cell wide too.

## Consequences
Half the vertical detail is lost, and the two colours of a cell are those chosen for eight
pixels. kitty's bytes are untouched. Cost outside kitty: one pass over each frame's bytes.
