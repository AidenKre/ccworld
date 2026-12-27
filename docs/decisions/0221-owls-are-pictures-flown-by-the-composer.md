# 0221. The keeper's owls are pictures, flown by the composer and cut by the lighthouse

Date: 2026-12-27
Status: accepted; the owner approved the design and the 9 px size on 2026-12-27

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
- Text, a bar, a box and the selection marker's cells win over an owl. It shows in the cells it
  has left, one placement for each rectangle of them, as a ship does (record 0183), so it
  passes behind a label. Dories stay hidden whole (record 0180).
- An owl's placements have keys of their own: its slot plus six for each further piece.
- The number of owls is the keeper's own running subagents, at most six: the number its label
  gives (`Session::subagents`, from its `SubagentStart` and `SubagentStop` hooks, or after a
  turn that left agents running, the number that end named). The sessions it starts send none.
  Without the hooks there is no count and no owl.
- Owls of agents already running when ccworld starts come out of the lighthouse like any
  other. No keeper, or a new one with no agents, calls them all home.
- A resized window has them placed on the new track in the same frame.

## Alternatives

- **Cut with the placement's source rectangle.** It cuts by whole rectangles, not along the
  tower's outline.
- **Put far owls under the text** (negative z-index). The tower is cell backgrounds and
  glyphs, so it would not hide them evenly (record 0179).

## Consequences

The longest keeper label hides none of six owls on a 136x40 window for a single frame: one
under it shows above or below. An owl's picture is at most 11x12 picture pixels, so it touches
at most 6x4 cells and takes at most 18 placements of one image (5 seen in flight). The terminal
adapter limits images, not placements.

An owl behind the tower is a new picture at each step, sent again each time. Anything else that
should hide an owl has to be taken out of its picture or given to the composer's `cover`.
