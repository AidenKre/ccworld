# 0150. A large scene holds its base picture as runs

Date: 2026-12-14
Status: proposed until the owner accepts the cost in CPU

## Context

Every frame starts from the base picture: the sea with the ice and the statics over it. A
scene keeps it beside the frame it paints, so the two are each a whole picture: 3,264,000
bytes apiece at 680 x 200. A scene of 240,000 pixels or more already tracks which blocks of
the frame were written, and takes only those from the base.

## Decision

Such a scene holds the base as runs of one colour, cut at every 64 pixels so that a block is
found through an index. The base is built in the frame's own pixels and packed from there. A
smaller scene takes the whole base on every paint and keeps it as pixels.

At 680 x 200 the runs and their index take about 558,000 bytes.

## Alternatives

Keeping one picture and painting the base again from its layers under each changed block
saves more, and was judged to cost over 2% of a core.

## Consequences

Measured on 2026-12-14 at 680 x 200, copies side by side for 600 s: the footprint fell by
2.7 to 3.2 MB, and by less than that in the mean of some runs on main (bench, 22.8 to 26.0
MB against 28.2 to 28.8). Instructions rose by 1.4 to 1.7% in the live bench. CPU rose from
3.6 to 4.6% of a core with the allocator of record 0149, and by about 0.3 of a point without
it. The pictures and the bytes written are the same.
