# 0064. `o` selects the lighthouse and the walk keys never do

Date: 2026-12-09
Status: accepted
Superseded in part by 0086: `L` selects the lighthouse and `o` does nothing; the walk keys still never do.
Superseded in part by 0095: the grid, its goal column and its going round are gone; the walk keys still never end on the lighthouse.
Superseded in part by 0095: a walk key from the lighthouse goes to the ship that way, not back to the ship that was selected.

## Context

Record 0041 made the lighthouse a cell of the second row, so `j`, `k`, `h` and `l` could stop on
it between ships, and `L` selected it while `o` opened the keeper from anywhere. The owner
decided that the walk keys belong to ships, and that the keeper is reached the way a ship is:
select, then Enter.

## Decision

- The lighthouse is not a cell of the walk. `h j k l` and the arrow keys never end on it, with
  any number of ships. The grid is the ships alone: its rows are the rows that hold a ship, the
  goal column and the going round at the edges are as in 0041, and `k` then `j` still returns
  to the same ship.
- `o` selects the lighthouse and opens nothing. `o` again, while it is selected, selects the
  ship that was selected before (the toggle `L` had).
- Enter while the lighthouse is selected opens the keeper, as before: `o` then Enter is the way
  to it. Enter on a ship still switches to its window.
- Chosen by the coordinator, not asked: `L` does nothing, and the toggle is not given to another
  key. `Tab` keeps its stop on the lighthouse while the keeper needs attention (0043). A mouse
  click on the lighthouse is unchanged.
- Decided by the owner on 2026-12-09: a walk key pressed while the lighthouse is selected only
  goes back to the ship that was selected, and does not move on from it; the next walk key
  moves from that ship. With no ship to go back to (none was selected, or it has since gone)
  the key selects the first ship. With no ship in the picture the lighthouse stays selected.
  Leaving the lighthouse is one step, so a key never jumps past the ship the eye is expecting.
- The key hint on the bottom border reads `o lighthouse` and the keys help of the README says
  `o` selects it and Enter opens the keeper.

## Alternatives

- **A walk key from the lighthouse goes back to the ship and moves on from it**, as if the
  lighthouse had never been selected. This was the coordinator's first choice; the owner chose
  the single step instead.
- **Keep `L` as a second key for the same toggle.** Two keys for one thing, and the help line
  would name both.
- **Keep the lighthouse a cell and add `o`.** The owner's reason for the change is that the walk
  must stay on ships.

## Consequences

- No test can walk onto the lighthouse any more; the property is checked over fleets of one to
  twelve ships and all four keys.
- A harbour whose second row held only the lighthouse had three rows for a walk; it now has
  one row fewer, so `j` and `k` from the row above go to the row below without stopping there.
- Opening the keeper is two presses, `o` and Enter, where one `o` did it before. A held `o`
  alternates between the lighthouse and the ship and opens nothing.
- End-to-end tests of the keeper key press `o`, then Enter.
