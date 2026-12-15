# 0165. Large frames shade the bars as they read them

Date: 2026-12-15
Status: accepted

## Context

At 680 × 200 the four ordinary bar rows cover 2,720 cells. Painting them on every
tick also records 680 blocks for base restoration and captures 2,720 cells for
fast snow, even where the picture under the bars held still.

## Decision

Leave the pixels under the bars on tracked canvases and blend the bar shade into
the pixels read by the whole-frame encoder, snow patches, and text backgrounds.
Report rows whose deferred shade changes to the encoder without marking them for
base restoration.

## Alternatives

Painting all the bars keeps later blends in drawing order. Use that path on small
canvases and when a later blend can overlap a bar, including when there is sea ice.

## Consequences

The encoder compares shaded pixels so raw changes that round to the same colour
preserve the octant choice and colour history. Text backgrounds average after
each pixel is shaded. The snow replay only captures cells painted onto the
canvas, and the same-screen reference paints its bars onto the canvas to check
both rendering paths.
