# 0221. The keeper's owls are pictures, flown by the composer and cut by the lighthouse

Date: 2026-12-27
Status: proposed; the owner judges the pictures

## Context

The keeper's running subagents are to fly round the lighthouse as lantern-carrying snowy owls.
Record 0180 draws owls as pictures over the cells, as dories are. An owl flies behind the
lighthouse on the far half of its circle, and the lighthouse is in the cells, under every
picture.

## Decision

- `world::owl` holds the flock and paints each owl's picture. `ui::compose` steps the flock
  and adds the pictures to the sprites it gives, over ships and dories.
- A picture is painted without the pixels the lighthouse or its roof covers, so the terminal
  needs no notion of depth.
- An owl is hidden whole under text, a bar or a box, as a dory is.
- The number of owls comes only from `Composer::set_owls`. The app does not call it yet.

## Alternatives

- **Cut with the placement's source rectangle.** It cuts by whole rectangles, not along the
  tower's outline.
- **Put far owls under the text** (negative z-index). The tower is cell backgrounds and
  glyphs, so it would not hide them evenly (record 0179).

## Consequences

An owl behind the tower is a new picture at each step, sent again each time. Anything else
that should hide an owl has to be taken out of its picture or given to the composer's `cover`.
