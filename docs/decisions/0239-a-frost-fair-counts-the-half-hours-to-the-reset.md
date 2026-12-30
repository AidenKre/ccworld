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
- `world::fair::ground` looks for the plot: the nearest to a usual place south west of the
  island with a free rink and five tents or more, else the one with the most. Taken is all land
  and harbour works, the fish rack, and round each berth the ship, its brackets, its dories and
  the longest label it can have. A tent with no room is left out. The search runs when the
  window, a berth, a name or a count of subagents changes, always for all eight tents, so
  none moves when another comes down.
- The tents are part of the base picture, which is built anew when their number or places
  change. Skaters are pictures laid over the cells as the owls are (record 0221), under every
  ship.
- Skaters, four beside one tent, five beside two and six from three on, come out for the first
  two minutes of every ten. No visit begins that the end would cut short.

## Alternatives

- **A state file for the moment the limit was hit.** The transcript already holds it.
- **Skaters all the time.** On a weekly limit they would redraw the ice for days.
- **Tents as pictures.** Terminals that show none would lose what the fair says.

## Consequences

A change to where labels go, or to how far a ship, its dories or its smoke reach, must be
matched in `ui::compose::fair`; its tests look for a tent under anything in six windows. A ship
under way passes over a tent, and one that ties up on the plot has the fair move. A terminal
without pictures shows the tents and no skaters. If the session that met the limit is no longer
among those read, the limit is not known, and there is no fair.
