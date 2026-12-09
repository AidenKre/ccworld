//! The grid the walk keys move over: cells at the same y are one row. `h` `l` go round a row,
//! `j` `k` go round the rows to the cell nearest in column (docs/decisions/0041).
//!
//! Must not know: sessions, files, terminal bytes, where ships lie.

use std::collections::BTreeSet;
use std::ops::Bound::{Excluded, Unbounded};

use super::Dir;

#[cfg(test)]
mod tests;

/// The cell one key goes to from `points[from]`, each point an (x, row y). Left and Right take
/// the next cell of the row that way, going round at its end, so each undoes the other. Up and
/// Down take the next occupied row, going round from the last to the first, and its cell
/// nearest in x; of two equally near, the western one. Cells on one spot keep index order.
/// `None` when there is nowhere to go or `from` is out of range.
pub fn nearest(from: usize, dir: Dir, points: &[(i32, i32)]) -> Option<usize> {
    nearest_at(from, dir, points, points.get(from)?.0)
}

/// [`nearest`] with Up and Down aiming for column `goal` instead of the column of `from`: the
/// column a run of vertical keys began in. Left and Right ignore it.
pub fn nearest_at(from: usize, dir: Dir, points: &[(i32, i32)], goal: i32) -> Option<usize> {
    let &(_, y) = points.get(from)?;
    let x = goal;
    let row = |of: i32| (0..points.len()).filter(move |&i| points[i].1 == of);
    match dir {
        Dir::Left | Dir::Right => {
            let mut line: Vec<usize> = row(y).collect();
            line.sort_by_key(|&i| (points[i].0, i));
            let at = line.iter().position(|&i| i == from)?;
            let step = if dir == Dir::Right { 1 } else { line.len() - 1 };
            Some(line[(at + step) % line.len()]).filter(|&to| to != from)
        }
        Dir::Up | Dir::Down => {
            let rows: BTreeSet<i32> = points.iter().map(|p| p.1).collect();
            let next = if dir == Dir::Down {
                let below = rows.range((Excluded(y), Unbounded)).next();
                below.or_else(|| rows.first())
            } else {
                rows.range(..y).next_back().or_else(|| rows.last())
            };
            let next = *next.filter(|&&r| r != y)?;
            row(next).min_by_key(|&i| (points[i].0.abs_diff(x), points[i].0, i))
        }
    }
}
