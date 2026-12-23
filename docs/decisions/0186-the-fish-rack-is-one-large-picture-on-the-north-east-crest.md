# 0186. The fish rack is one large picture on the north-east crest

Date: 2026-12-23
Status: accepted; the owner chose this look from three mock-ups

## Context
The bars on the fish rack show the output of the last hours. On the small rack by the harbour a
cottage's roof stood over half of them, a bar was one pixel wide, and a cell's two colours
smeared what was left.

## Decision
- One rack, on the north-east crest, where no house or pine reaches it: eight bars for the last
  eight hours, the oldest at the left, two pixels wide and at most eight deep. The view at twice
  the scale shows the same rack at twice the size.
- While the terminal lays pictures over its cells the rack is a picture of its own, made by the
  function that paints the cells (`world::cutout`) and cut under labels and boxes as a ship's
  is (0183). It lies under every ship and dory. Without pictures it is painted into the base
  picture, over the standing things.
- The picture is made again only when a bar's length in pixels changes. The base is built again
  only when what it holds of the rack changes.

## Alternatives
- **Keep the two small racks and paint around what covers them.** Four pixels of depth cannot
  tell hours apart.
- **The large rack in cells on every terminal.** Its browns and the snow run into each other.
- **Paint it with the standing things.** Every change would paint the whole land again.

## Consequences
Snow, the alarm's shafts and the beam's shaft pass behind the picture, as they do behind a
ship's. A thing built on the north-east crest later has to keep clear of the rack, which lies
over all that stands there.
