# 0094. The water map belongs to the scene

Date: 2026-12-10
Status: accepted

## Context

A dory keeps to open water: its spot, its way out and its way round are worked out against a
map of the pixels the land, the rocks, the harbour works and the things on the land cover.
That map was first kept for the last four views in a process-global cache, as a covered bitmap
and a `u32` sum per pixel of the whole picture. At 4000 x 1000 cells, the largest window
supported, that is about 128 MB a view, up to four of them still held after the window shrank.
It was built on the compose path of the first frame with a dory out, painting the statics and
the land mask a second time, and every point a search asked about locked and scanned the cache.

## Decision

- The water map belongs to the scene. `Scene::for_view` reads it once, from the land mask it
  already holds, painting the two grounds on its own frame canvases before the first frame
  covers them, and it goes when the scene does: a resize drops it with the old scene. It is
  passed down (`&Water`) to the plans, the searches and `clear`; nothing looks it up.
- It keeps only the rows a dory on the sea can reach, one bit a pixel. Anything off those rows
  or off the picture's sides counts as covered, and `clear` keeps the lantern's glow, which
  reaches past the bow, inside the sides too, so no spot or way runs where the dory or its glow
  would be cut off.
- A dory with no open water in reach still counts toward the fleet cap (`FLEET_DORIES`) and
  toward its ship's subagents, but has no plan and is not drawn.

## Alternatives

- **Keep the global cache, smaller.** It would still outlive the window size it was made for,
  and the search would still lock it once per point.
- **Build the map lazily on the first frame with a dory out.** That frame already pays for the
  plans; the scene build is where a resize is expected to cost.
- **Prefix sums per pixel, as before.** One read per box instead of a few words per row, at 32
  times the memory; the boxes asked about are a dozen rows high, so the rows are cheap to scan.
- **Hand an unreachable dory's place in the cap to another ship.** The cap is on dories out, not
  drawn, so the fleet would change which dories are out as ships move; the count would no longer
  follow the subagents.

## Consequences

- A scene is a little slower to build: the map is read even when no dory is ever out. Measured
  on 2026-12-10 (Linux, 4 cores, release, full fleet, first frame after a resize, 3 runs), the
  first frame took 29 to 31 ms at 136 x 40, 106 to 107 ms at 272 x 80 and 19.3 to 19.7 s at
  4000 x 1000, against 25 to 28 ms, 108 to 119 ms and 20.5 to 20.7 s before the dories kept to
  open water and 42 to 57 ms, 142 to 161 ms and 27.2 to 28.6 s with the global cache. Peak RSS
  at 4000 x 1000 was 994 MB, against 990 MB before and 1,143 MB with the cache; after shrinking
  back to 136 x 40 the process held 94 MB, against 156 MB and 220 MB.
- Drawing without a scene (`paint_fleet`, the gallery, tests) reads the map afresh, and only
  when a dory is out.
- Plans are still remembered by view; a map passed with a view must be that view's own.
- A frame can show fewer dories than the fleet cap allows while some sit behind land.
