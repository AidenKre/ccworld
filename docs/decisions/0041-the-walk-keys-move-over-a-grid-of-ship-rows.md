# 0041. The walk keys move over a grid of ship rows

Date: 2026-12-08
Status: accepted
Superseded in part by 0064: the lighthouse is no longer a cell of the second row; a walk key never lands on it.
Superseded by 0095: the walk keys go to the nearest ship drawn that way, never round, and go back along the run.

## Decision

`h j k l` and the arrows move over cells, not over distances. A ship's cell is the slot it
holds, also while it sails there; bobbing and the drawn spot play no part. Cells at the same
height (`layout::ROWS`) are a row.

- `h` and `l` go to the next cell of the row that way, and go round at its end.
- `j` and `k` go to the next occupied row that way, round from the last to the first, to its
  cell nearest in column; of two equally near, the western one. The column is a goal kept, as a
  text editor keeps one: the first `j` or `k` of a run records the column of the cell it leaves,
  and every following one aims for that column, not for the column the last move landed in.
  Any other key, and any other change of the selection (the session list changing it, a
  rename), forgets the goal.
- A key with nowhere to go changes nothing.
- The lighthouse is a cell of the second row, while two or more ships are drawn.
- A selected ship that is not in the picture is walked from the slot it holds, or from the
  last slot of its area when it holds none.

This replaces the part of record 0036 that says a walk key never ends on the lighthouse. With
one ship or none, no key leaves a ship for it, as before. `L` is unchanged, and so is `Tab`.

## Why

The owner wants the cursor to follow a grid. Picking the nearest ship by pixel distance
crossed rows on a sideways key, and with ships spread round the island, holding one key could
swap between two ships for ever.

## Alternatives

- **Stop at the edges.** A key at the end of a row would then not be undone by its opposite
  from the other end, and the walk went round at the edges before.
- **Aim for the column of the cell the key leaves, every time.** `k` from the ship at x = 157
  to the nearest ship above at x = 200, then `j` from there to the ship nearest x = 200 below,
  which is not the ship it began on. The owner wants `k` then `j` to come back, always.
- **Leave the lighthouse out.** It stands between the ships and could only be picked with `L`.
- **The lighthouse as a row of its own.** Every move up or down would have to pass through it.

## Consequences

- `h` and `l` always undo each other, and so do `j` and `k`. A run of `k` retraced by the same
  number of `j` visits the same cells in the reverse order, going round included, as long as
  the cells did not change in between.
- The goal column is state the picture does not show: the same key from the same ship goes
  somewhere else after an `h` than after a `k`. It lives in the selection and is cleared by
  everything that moves or restates the selection.
- Holding one key visits one row or one ship per row, not the whole harbour. Any cell can be
  reached with the four keys.
- On a row with one cell, `h` and `l` do nothing.
- Moving up or down through the middle can stop on the lighthouse.
