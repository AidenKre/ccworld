# 0186. The fish on the racks are hung over standing things painted empty

Date: 2026-12-23
Status: accepted

## Context
The bars on the fish racks show the output of the last hours, so they change while a window
keeps its size. The standing things are painted once for a size, into a layer of runs, and
other things are painted after the racks, over them: a cottage's roof and chimney stand in
front of the left half of the coarse view's rack.

## Decision
The standing things are painted with the racks empty. A scene also paints the things once with
every bar full on a scratch canvas and keeps, for each pixel a bar can cover, the colour it has
there. A new base picture lays these over the standing things for the bars' present lengths, and
the base is built again only when a length in pixels changes.

## Alternatives
Painting the standing things again on every change repaints the whole land and allocates a
canvas of the window's size. Painting the bars onto every frame costs time on every frame and
ignores what stands in front of them.

## Consequences
No two bars may share a pixel, and a bar's pixel must not look different because another bar is
full. A rack that moves, or a thing that moves in front of one, keeps to that; the tests in
`world/things/racks` compare every length of every bar with a picture painted fresh.
