# 0055. Sea routes and sail edges follow the view; a resize snaps ships

Date: 2026-12-09
Status: accepted

## Context

After record 0054 the picture fills the window, but the sea grid ships route over covered
only the 136 x 40 view (columns -168 to 440 world units) and the edges ships sail in from
and off to were fixed at -160 and 432. In a wider window those places are inside the
picture: a new ship would appear, and a leaving one vanish, in open sea. A window resize
also has to leave the ships alone: the next step (#222) moves slots with the window, and a
moved slot would send every ship sailing on each step of a drag.

## Decision

`SeaGrid::for_view(&View)` builds the grid from 43 world units beyond the visible left edge
to 43 beyond the right one, over the view's sea rows; `sail_edges(&View)` gives the edges
35 units beyond the visible ones. At 136 x 40 they are the old grid and `-160` / `432`.
Grid columns lie on the lattice of the 136 x 40 grid (-168 plus whole cells of 4 units), so
a window's width moves where the grid ends, not where its cells are. `Motion` keeps the
view it plans for, builds its grid for it on the first `advance` after it changed, and
`Motion::resize(&View)` snaps: every live ship rests at its slot with no voyage, waiting ones
included, and ghosts are dropped. The same view changes nothing. The composer calls it with
the scene's view before the ships of a frame move.

## Alternatives

- **Keep the 136 x 40 grid and edges, and clamp ships to the picture.** Ships would then
  sail along the picture's edge or pop in at a fixed place: not a sail in from the sea.
- **A grid cell lattice anchored at the visible left edge.** Routes between the same two
  places would bend a little differently in every window width, and a drag would change
  them at every size; the fixed lattice keeps them the same where the water is the same.
- **Let ships sail to their new places on a resize.** A drag crosses many sizes; the fleet
  would be in motion for as long as it lasts, and the cell-change budget does not allow it.

## Consequences

- The grid has more cells in a bigger window: 9,765 at 137 x 43, 38,190 at 272 x 80 and
  85,877 at 400 x 120, built in 6, 24 and 53 ms in a release build, once per size passed
  (the same tick as the scene, which costs more). Planning three routes on the 400 x 120
  grid takes 0.7 ms in a release build, so `ROUTES_PER_TICK` stays 3.
- A resize shows the ships jumping to their slots: accepted, as for the spotlight's glide
  and the sprite cache, which restart with the scene.
- `SAIL_EDGE_LEFT` and `SAIL_EDGE_RIGHT` stay as the edges of the 136 x 40 view, which the
  gallery's route entry and the tests use.
