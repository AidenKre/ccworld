# 0098. A working keeper's label shows its rate and stays put

Date: 2026-12-10
Status: superseded in part by 0102
Supersedes in part 0043, the label's wording for a working keeper, 0060, that ccworld does not
read an adopted keeper's transcript, and 0070, that the label's cells follow from its own width.

## Context

A working keeper's label said `keeper working`, so the owner could not see what the keeper was
using. A rate in its place changes width from second to second, and a label centred on its own
width (0070) would then slide about the island.

## Decision

- A working keeper's label says what a ship's does: `keeper 42 t/s · 2 agents`. The other states
  keep their words, `keeper idle` among them.
- The label's first cell is that of its words with each run of digits counted as three cells and
  the count of agents left out (`ui::text::keeper_room`). The row is found from the same cells.
  So no figure and no agent starting or ending moves it; a change of state may.

## Alternatives

- **Centre the whole label, agents included.** The words would jump about five cells each time
  the first agent starts or the last one ends.
- **One fixed column for every state.** Long states, such as the plan limit with its reset time,
  would sit far off the island's middle.

## Consequences

- With agents the label is no longer centred: they hang to the right, about five cells past the
  middle, still on the island.
- A figure of other than three digits leaves the words up to a cell or two off centre.
- 0060 says ccworld does not read an adopted keeper's transcript. It does, as for every live
  session, and the keeper's rate and share of usage come from it.
