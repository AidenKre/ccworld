# 0193. A gallery entry's pins are one line per tile of its picture

Date: 2026-12-24
Status: accepted

## Context
Each entry's pin file had one hash per tick. A change to one part of the picture, such as the
key line under the harbour, rewrote every line of every entry that shows it, so two branches that
change different places conflicted in the pin files and had to be pinned again.

## Decision
A pin file states the picture's size and tick count, then has one line for each tile of an 8 x 5
grid, holding one 64-bit FNV-1a hash for each of up to eight equal spans of the ticks, with a
blank line between tiles. A failure names each differing tile, its pixels and its ticks.

## Alternatives
- A line per tick and tile: keeps the exact tick, but a change over a whole story rewrites up to
  40 lines for each tick, and ticks of one tile sit on adjacent lines.
- Tile lines with no blank line between them: git takes changes to adjacent lines as a conflict,
  so two neighbouring tiles would not merge.
- A merge driver for the old files: it has to be configured on each clone, and GitHub runs none.

## Consequences
Every pixel of every tick is still in exactly one hash. Branches that change different tiles
merge without a re-pin; two that change one tile, or the tick count or size of one entry, still
conflict. A failure names a span of ticks, not the first tick: draw the entry (`make gallery`) to
see which. The files are several times larger. Revisit the grid if unrelated changes still share
tiles.
