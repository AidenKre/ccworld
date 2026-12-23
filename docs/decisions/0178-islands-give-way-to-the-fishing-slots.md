# 0178. Islands of the open water give way to the fishing slots

Date: 2026-12-22
Status: accepted

## Context

A window bigger than 136 x 40 showed the harbour as a full square in empty water. The fishing
slots move out into that water with the window (0084): across with its width, up and down with
its height, so over all sizes a slot passes over almost every point of the open sea. An island
there is in some ship's way at some size.

## Decision

Islands stand outside the sea of the 136 x 40 view, at most one to a cell of a world grid with
its rows slid sideways, from the position alone, gathered in loose groups; about one in six is
big. The share of cells with an island rises with the distance from the harbour, and the groups
reach further, so a window shows more islands for its water the bigger it is, while the water
round the harbour stays open. An island lies anywhere inside its cell and gives way to a
neighbour of higher rank (big ones first) within 60 world units. A view shows an island only if it lies wholly below the view's horizon and its coast
keeps 50 world units from every fishing slot's hull and stays out from under the dories
(`geo::isles::Shown`). The slots never move for an island: they are worked out with no
islands (`route::open_at_home`), and the islands to show follow from them.

## Alternatives

- **Shorten a slot's move round an island**, as round an islet (0175). It undoes what 0084
  promises in most windows and could bring two ships closer than at 136 x 40.
- **Keep islands where no slot ever lies.** There is no such water.
- **A list of islands built for the window.** A cell answers for itself and its neighbours, so
  nothing grows with the window but the picture of the land.
- **The same share of islands everywhere.** The count then only follows the window's area, and
  the owner asked for a sea that gets fuller as the window grows.
- **The share by the window's size.** An island would appear or go with a resize anywhere, not
  only where a ship lies.
- **A margin inside each cell to keep islands apart.** The margin left so little room up and
  down that the rows showed once most cells held an island.

## Consequences

- An island keeps its place and shape, but a resize can take one away or bring it back where a
  slot has moved.
- `geo::land` is the home waters alone; what a window shows is `geo::land_in`.
- The land mask grows with the islands in sight.
- A point in an island's box asks the cells round it too, which a `Lookup` keeps.
- Changing a fishing slot, a cell's size or a seed changes which islands a window shows; the
  island tests hold the counts at 272 x 80, 408 x 120 and 680 x 200.
