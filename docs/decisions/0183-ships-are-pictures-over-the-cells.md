# 0183. Ships are pictures over the cells, cut to the cells they are given

Date: 2026-12-23
Status: accepted; the owner approved the look on 2026-12-23. Adds to 0180, whose rule that a dory is hidden whole stands, and supersedes
its raw RGBA upload and its pictures in device pixels

## Context

A cell shows two colours, so a ship drawn in cells loses its rigging, its ports and the edge
of its flames. A dory shown as a picture (0180) keeps every pixel. A ship is harder: it
carries what the session is doing, a label may lie on it, it bobs, and it is far larger, so a
picture sent carelessly costs hundreds of kilobytes.

## Decision

- While the terminal lays pictures over its cells, the scene leaves the ships out of the
  frame and hands each out as pieces: the hull with all that keeps still on it (shadow,
  reflection, cable, sails, frost, the crystal's block, the flag's staff, the ice round it,
  firelight, lantern light), and over it the flag's cloth, the flames and the glint.
  What lies on the water, a wake and a fire's glow, stays in the cells. Without pictures the
  ships are painted into the cells as before.
- Both come from the same painting functions: a piece is what they paint, cut out of its
  ground by painting it over black and over white (`world::cutout`).
- A piece is made anew only when what it shows changes. A hull that sails or bobs is one
  placement moved. Cloths are shared by colour, pose, side and length; flames are kept for
  the twenty steps of a fire's round; the glint is one star.
- A picture is held in picture pixels, two across a cell and four down. The adapter enlarges
  it to the cells' size as it sends it, deflated by a small encoder of its own (fixed
  Huffman codes, runs of one pixel and repeated rows). No dependency is added.
- The adapter knows a picture by its content, keeps one it no longer shows for sixty frames,
  and sends all again after a full repaint or a change of cell size.
- The composer takes from each piece the cells of the bars, of the text layer (labels and
  the cells the selection marker keeps) and of a box drawn over the frame. What is left is
  shown as up to a few placements of the same picture, each with a source rectangle.
- Order: a nearer ship lies over a farther one, a ship's own pieces in the order above, and a
  dory over the ships whose waterline it has passed.
- The beam's pool is painted onto the picture of the ship it rests on, once it is there. Its
  shaft, the alarm's shafts and the snow pass behind every picture.

## Alternatives

- **Keep the ships in the cells and lay only their solid pixels over them.** Shadow and
  light would be drawn twice or stay coarse, and a bob would still repaint the cells.
- **Hide a ship a label touches**, as a dory is hidden. A ship is what the label names.
- **Send pictures in device pixels, raw.** A hull is 270 KB at 10 x 20 cells.
- **Light every picture under the beam.** A picture a moving pool crosses would be sent at
  every step.
- **A zlib crate.** The pictures are runs of one colour; fixed codes and copies reach them.

## Consequences

A ship is as sharp as a dory, and a ship that only moves changes no cell. Under a label the
cells show the sea, not a tint of the ship. A flake of snow, a shaft of light and the pool on
a ship the beam does not rest on are not seen on a ship. The harness of the scenario tests
reports no pictures unless a story asks for them, so the stories go on reading ships from the
cells. `ccworld bench` composes the ships as pictures. A fire's glow on the water lies under the
burning hull's picture, where in the cells it reddens the hull's lowest rows.
