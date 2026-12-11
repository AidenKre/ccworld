# 0096. Stopped ships tie up at the gray dock and blocked ones at the wooden docks

Date: 2026-12-10
Status: accepted

## Context

Done, anchored and limited ships lay in the anchorage, a ring of twelve slots round the island,
and only blocked ships used the berths, which stood off the docks. The owner chose a picture
(`mockup.png` in the handoff notes, "looks good, let's go with that"): every ship that is not
working ties up at a dock, and waits offshore only when its dock is full. Record 0040 numbers
the slots and closes the gaps; this keeps that and changes which ships go where. An earlier
attempt (branch `claude/two-docks`, 3 + 2 berths, with ranks) was not taken.

## Decision

- Two docks, and neither takes the other's ships. The gray dock (`Area::Calm`, the breakwater
  south of the island) takes done, anchored and limited ships in six berths: the island side
  1 to 3 from the shore end east, then the outer side 4 to 6. The wooden docks (`Area::Pier`,
  the two wharves) take blocked ships in four: west top, east top, west bottom, east bottom.
- A berth on the near (north) side of its dock has its hull a pixel or two from it and its
  label above; one on the far side hangs so that a three-master's masthead has one row of water
  between it and the dock in the smallest window, with its label below. The waterlines are
  measured against the drawn docks at both zooms (`world/layout/tests/moor.rs`).
- The anchorage holds only ships that find their dock full: nine slots, the north row from the
  middle outward and three south slots clear of the gray dock's outer row. Eight is the most
  that can wait: twelve blocked ships less four wooden berths. A ship with no area and no place
  yet (an error first seen) goes to the gray dock.
- A dock fills its lowest free number. A berth that frees goes first to the ship waiting for
  that dock with the highest anchorage number, so the anchorage keeps its numbers without a gap;
  a ship in error is not called in. A waiting ship sent to the other dock keeps its anchorage
  number. With nobody waiting, 0040's rule closes the gap.
- Only a ship lying in the anchorage rides at anchor (draws a cable).
- A label that cannot sit on its usual side of its ship tries the other side before it drifts
  to the rows around (`ui::labels::free_spot`), so it stays right beside its ship.

- A voyage takes 5 s at most (`motion::VOYAGE_MAX_MS`), the trip from the wooden docks round
  the island to the gray dock included, so a ship sails faster on it: the voyage story allows
  9 pixels a 200 ms step in the smallest window. The owner: that trip "should not be more than
  5 seconds. We can increase the speed limit of the ship to account for that."

## Alternatives

- **Let that one trip take longer than 5 s, keeping 8 pixels a step.** The owner chose speed.
- **Ranks (done before anchored), as `claude/two-docks` had.** Not in the picture the owner
  chose; it moved seated ships out for arrivals.
- **The far-side hull a pixel or two from the dock.** The far side's gap is to the masthead,
  which differs by rig; the tallest rig decides, and shorter rigs show more water.

## Consequences

- Ten berths where there were eight; a fifth blocked or seventh stopped ship waits offshore.
- The anchorage's south row lost its middle three slots to the gray dock's outer berths.
- On the gray dock the berths are 41 units (about 11 cells) apart and a label is longer, so the
  middle label of a row sits one row further out than its neighbours'.
