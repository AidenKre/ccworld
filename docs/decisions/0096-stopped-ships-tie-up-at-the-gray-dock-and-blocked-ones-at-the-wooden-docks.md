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
- A ship's label hangs at one fixed spot under its hull, whatever else is in the harbour: it
  begins on the cell row after the last row the ship's marker could reach (so the label never
  moves when the ship is selected) and one cell in from the left edge of the ship's sprite; a
  ship of the gray dock or the anchorage, where ships lie side by side, hangs it from the left
  edge of its slot (`world::layout::PITCH` wide, about 9 cells of label with an empty cell
  after) so a row of labels tile. Every label is at most 18 cells wide (`ui::labels::FREE_CELLS`),
  or the slot's cells in a row. Words that do not fit one line go on a second, the name above
  its figure, and what still does not fit is cut with `…`; never more than two lines. Labels may
  lie over ships, the lighthouse and each other, the selected ship's last; nothing slides, flips
  or drops a row to avoid anything. This replaced the search that tried the usual side, the rows
  round it, the other side of the hull and a slide past a tower, on the owner's direction
  (2026-12-11): "labels always stay in the same location ... truncate or maybe let them go down
  2 lines ... more useful than artistic". Labels below the near-side berths now lie on the dock
  and on the masts of the row below.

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
- Superseded by 0231, the label now rides with its ship: While a ship sails, its label hangs where it will hang once the ship is moored: the anchor
  takes the slot's place for the label's spot and the row under it (`ui::compose::text::anchor`),
  so a label never rides over another ship's while the two cross, at the cost that a label may
  sit under an empty berth for up to 5 seconds.
- A limited ship's label, and the keeper's, says only `limit`; when the limit lifts is in the
  panel's line and the top bar, which follow the 12 or 24 hour setting (owner, 2026-12-12).
- On the gray dock the berths are 41 units (about 11 cells) apart, so a label there is cut to 9
  cells: a figure such as `done 3m` fits, `permission 2m` does not and shows as `permissi…`.
