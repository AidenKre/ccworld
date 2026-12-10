# 0065. The largest supported window is 4000 x 1000 cells

Date: 2026-12-09
Status: accepted

## Context

The harbour now fills any window of at least 136 x 40 cells (0054), and the cost of a frame
grows with the window. The budgets in `CONSTRAINTS.md` that grow with the window (mean output
of 100,000 bytes a frame, changed cells a frame) have to hold at every size the app is
expected to meet. Scene build time has no limit there, only "must not grow". Past
the benched sizes the mean first rose above 100,000 bytes (119,544 at 680 x 200, 299,135 at
1000 x 400), until density scaling (0063) brought it to 93,690 at 4000 x 1000. The cost of a
window that no terminal on the owner's machines reaches is not worth more code.

## Decision

4000 x 1000 cells is the largest window ccworld supports. The output-bytes and changed-cells
budgets in `CONSTRAINTS.md` are kept at every size up to it; those two were measured at
4000 x 1000 by a one-off harness, not by a bench. Frame cost and memory were measured up to
408 x 120 cells, and CPU at 272 x 80, so none of them is shown to hold at 4000 x 1000. Above
it nothing is promised, and no work is done to make a larger window cheaper.

## Alternatives

- **No limit.** Each doubling of width would need its own cap on whatever still grows with the
  picture (the sea glints loop over every column), for windows nobody has.
- **Refuse or crop a window above the limit.** More behaviour to build and test for no reader.

## Consequences

- Benches, record 0063 and `CONSTRAINTS.md` name sizes only up to 4000 x 1000.
- A bug that shows only in a larger window is not a bug to fix unless it also shows in a
  supported one.
- Reason to revisit: a real terminal larger than this, such as a very large display at a small
  font, or a budget that no longer holds at 4000 x 1000.
