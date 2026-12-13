//! Which cells of the next frame a diff writes.
//!
//! Must not know: escape sequences, the cursor.

use crate::frame::{Cell, Frame};

/// The cells a diff writes, found without a frame-sized list unless the frames hold enlarged
/// characters.
pub(super) enum Plan<'a> {
    /// Every cell: the screen is cleared first.
    All,
    /// The cells whose word differs from these, the shown frame's: neither frame has an
    /// enlarged character, so a write reaches no cell but its own, and neither has a cell
    /// outside its word, so equal words are equal cells.
    Changed(&'a [u64]),
    /// The cells that differ from this shown frame, with no enlarged character in either frame
    /// but some cells that are not in their word.
    Differing(&'a Frame),
    /// Exactly these cells.
    Marked(Marks),
}

/// A set of cell indexes, one bit each.
pub(super) struct Marks(Vec<u64>);

impl Marks {
    fn new(cells: usize) -> Marks {
        Marks(vec![0; cells.div_ceil(64)])
    }

    /// Adds `i`; false when it was there already or lies past the end.
    fn insert(&mut self, i: usize) -> bool {
        let Some(word) = self.0.get_mut(i / 64) else {
            return false;
        };
        let bit = 1 << (i % 64);
        let fresh = *word & bit == 0;
        *word |= bit;
        fresh
    }

    fn contains(&self, i: usize) -> bool {
        self.0.get(i / 64).is_some_and(|w| w & (1 << (i % 64)) != 0)
    }
}

impl<'a> Plan<'a> {
    /// What to write over a screen showing `prev` to show `next`, which has its size.
    pub(super) fn of(prev: &'a Frame, next: &Frame) -> Plan<'a> {
        if prev.has_enlarged() || next.has_enlarged() {
            Plan::Marked(marked(prev, next))
        } else if prev.has_kept() || next.has_kept() {
            Plan::Differing(prev)
        } else {
            Plan::Changed(prev.words())
        }
    }

    /// Whether to write cell `i` of `next`.
    pub(super) fn wants(&self, i: usize, next: &Frame) -> bool {
        match self {
            Plan::All => true,
            Plan::Changed(prev) => prev.get(i) != next.words().get(i),
            Plan::Differing(prev) => !prev.same_at(next, i),
            Plan::Marked(marks) => marks.contains(i),
        }
    }

    /// Whether the cells this plan writes can be written in any order: no cell is enlarged, so
    /// a write reaches no cell but its own.
    pub(super) fn keeps_order_free(&self) -> bool {
        matches!(self, Plan::Changed(_) | Plan::Differing(_))
    }

    /// Whether the row of `next` that starts at index `first` and is `len` cells long can be
    /// passed over unread: it is what the screen shows already.
    pub(super) fn row_is_unchanged(&self, first: usize, len: usize, next: &Frame) -> bool {
        match self {
            Plan::Changed(prev) => {
                prev.get(first..first + len) == next.words().get(first..first + len)
            }
            Plan::All | Plan::Differing(_) | Plan::Marked(_) => false,
        }
    }
}

/// Which cells of `next` to write over a screen showing `prev` of the same size, where one of
/// them has enlarged characters.
///
/// kitty erases an enlarged character whole when any cell of its block is written, so a write
/// into an old block brings back every cell of that block, and a change anywhere in a new
/// block rewrites its `Scaled` cell, whose own write may land in further old blocks and paints
/// over any glyph inside its own. The answer is the least set closed under those rules, so the
/// order cells are taken in does not matter.
fn marked(prev: &Frame, next: &Frame) -> Marks {
    let (old, new) = (Owners::of(prev), Owners::of(next));
    let cells = next.words().len();
    let mut write = Marks::new(cells);
    let mut erased = Marks::new(cells);
    let mut pending = Vec::new();
    for seed in (0..cells).filter(|&i| !prev.same_at(next, i)) {
        pending.push(seed);
        while let Some(i) = pending.pop() {
            let own = (next.cell_at(i) != Some(Cell::Covered)).then_some(i);
            let owner = new.get(i);
            for t in own.into_iter().chain(owner) {
                if !write.insert(t) {
                    continue;
                }
                for p in area(next, t) {
                    // A glyph the frame put inside the block is painted over, so it is due again.
                    pending.push(p);
                    if let Some(o) = old.get(p)
                        && erased.insert(o)
                    {
                        pending.extend(area(prev, o));
                    }
                }
            }
        }
    }
    write
}

/// For each index a `Scaled` cell covers, the index of that cell; where blocks overlap, the
/// later cell's. Sorted by covered index, so it holds the covered cells and no more.
struct Owners(Vec<(usize, usize)>);

impl Owners {
    fn of(f: &Frame) -> Owners {
        let mut pairs = Vec::new();
        if f.has_enlarged() {
            for (i, cell) in f.cells().enumerate() {
                if matches!(cell, Cell::Scaled { .. }) {
                    pairs.extend(area(f, i).map(|p| (p, i)));
                }
            }
        }
        // The sort keeps the order of equal keys, so the last of a run is the later cell.
        pairs.sort_by_key(|&(p, _)| p);
        Owners(pairs)
    }

    fn get(&self, p: usize) -> Option<usize> {
        let after = self.0.partition_point(|&(q, _)| q <= p);
        let (q, owner) = *self.0.get(after.checked_sub(1)?)?;
        (q == p).then_some(owner)
    }
}

/// The indexes a write of cell `i` of `f` paints: its block, clipped to the frame, for a
/// `Scaled` cell, else just `i`.
pub(super) fn area(f: &Frame, i: usize) -> impl Iterator<Item = usize> {
    let (cols, rows) = (usize::from(f.cols()), usize::from(f.rows()));
    let side = match f.cell_at(i) {
        Some(Cell::Scaled { scale, .. }) => usize::from(scale),
        _ => 1,
    };
    let (row, col) = (i / cols.max(1), i % cols.max(1));
    (row..(row + side).min(rows))
        .flat_map(move |r| (col..(col + side).min(cols)).map(move |c| r * cols + c))
}
