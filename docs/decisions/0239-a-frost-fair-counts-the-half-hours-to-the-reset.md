# 0239. A frost fair on the ice counts the half hours to the reset

Date: 2026-12-30
Status: accepted

## Context

At the plan limit the sea freezes and nothing can be done until the reset. The picture is to
say so, and roughly for how long, with a fair on the ice. It must not cover a ship, a label, the
panel or the lighthouse, never stand on open water, and be the same after a restart.

## Decision

- The fair is worked out from the wall clock, the limit's reset and the moment the limit was
  first hit, and keeps no state of its own. `PlanLimit` carries that moment, read from the time
  of the first transcript line that reports the limit for that reset. A restart reads the same
  line and shows the same tents.
- It opens ten minutes after the limit was hit. A tent stands for each half hour begun until
  one minute before the reset, at most eight. A limit with no such time left has no fair.
- It stands only while the ice shown is full, so nothing that keeps the sea open can leave a
  tent on water, and it is gone as soon as the limit is, before the thaw starts.
- `world::fair::ground` sets out eight places evenly round an oval with the island in its
  middle, out to the edges of the sea and at most 440 by 230 pixels from the middle: in a
  bigger window eight tents farther apart are not seen as one ring. A tent stands on its place
  or at the nearest free spot. A few smaller and turned ovals are tried, and one is taken over
  the first only if its tents are much nearer to their places, so that a ship that ties up
  moves the tent it meets and seldom the ring. Tents that had to stand aside past each other
  change numbers, so that the ring and its colours always go round in order. Taken is all land
  and harbour works, the fish rack, and round each berth the ship, its brackets, the longest
  label it can have and the water its dories row and fish on: that of the first two dories for a
  ship with one or two subagents, and of a whole crew for one with more. A tent is given ice
  before its door for the skaters where there is any, and stands without it rather than not at
  all; one with no room is left out. This runs when the window, a berth, a name or the water of
  a crew changes, always for all eight tents, so none moves when another comes down.
- The cloths go red, blue, green, blue round the oval. The tents come down so that four, and
  then two, are evenly round it again: the blue ones first, then the green, then the red one
  on the far side. The last stands in front, south west of the island.
- Lanterns on the ice join the places all round, and stay lit until the last tent goes: the
  ring is seen at once with them, also when few tents are left.
- Tents and lanterns are part of the base picture, which is built anew when their number or
  places change. Skaters are pictures laid over the cells as the owls are (record 0221), under
  every ship.
- Skaters, four beside one tent, five beside two and six from three on, come out for the first
  four minutes of every ten, each at another tent where there are enough. Their number is that
  of the tents that still stand when the visit ends, so none vanishes when one comes down
  meanwhile. They go from place to place round the island, outside one tent and inside the next,
  halt at a door now and then, and turn back at every third halt. `world::fair::lane` tries a
  curve in many shapes and takes the first that is clear of land, tents and everything taken;
  where there is none it looks for a way round. Where the next tent cannot be reached the way
  leads to one beyond it, and from a tent cut off from all others a skater goes out over the ice
  about it and back. The whole round of a visit is worked out when the visit begins, for the
  tents that will still stand when it ends. No visit begins that the end would cut short.
- No two skaters travel as one. The rounds of a visit are compared step by step when they are
  planned, and one who would go along with another takes the first of 36 manners in which the
  two only meet: other tents to halt and turn at, the other way about, or a longer first halt.
  Where none will do, it is the one that keeps them apart the most. This takes some 5 ms at
  most, once in a visit and again when the ice changes during it.

## Alternatives

- **A state file for the moment the limit was hit.** The transcript already holds it.
- **Skaters all the time.** On a weekly limit they would redraw the ice for days.
- **All tents on one plot beside the island, about a rink.** It looks like a heap of tents and
  not like a fair, and leaves the skaters no room.
- **Lanterns on posts, or a skate track, between the tents.** A post one pixel wide breaks up
  in the cells, and a track is lost among the cracks of the ice.
- **One box round a ship as wide as its dories ever go.** Two ships at work then take the south
  west and the east of the smallest window whole, and the tents crowd in what is left.
- **Tents as pictures.** Terminals that show none would lose what the fair says.

## Consequences

A change to where labels go, or to how far a ship, its dories or its smoke reach, must be
matched in `ui::compose::fair`; its tests look for a tent under anything in six windows. A ship
under way passes over a tent. When a ship ties up, or sends out its first or its third dory,
during a visit the skaters may jump to other ways. In windows 40 or 41 rows high with
ten ships or more the free ice is in pieces: a few tents then stand close together, and the
skaters keep to the piece they come out on, where two may go side by side for minutes and one
may hide another for some 20 seconds. A terminal without pictures shows the tents and lanterns and no skaters. If the session
that met the limit is no longer among those read, the limit is not known, and there is no fair.
