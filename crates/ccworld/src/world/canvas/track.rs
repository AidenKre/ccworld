//! Which blocks of a canvas were written since a reader last looked, so that a reader that
//! keeps its own memory of the canvas (the octant encoder) goes through the blocks that
//! changed and not through every cell, and so that a canvas made again from the same base
//! puts back only the blocks it wrote.
//!
//! Must not know: colours, cells, or who reads the changes.

use std::sync::atomic::{AtomicU64, Ordering};

/// Cells across a block.
pub const BLOCK_CELLS: usize = 4;
/// Pixels across a block.
pub(super) const BLOCK_W: usize = 2 * BLOCK_CELLS;
/// Pixels down a block: one row of cells.
pub(super) const BLOCK_H: usize = 4;
/// A block's size in pixels, across and down, as `Canvas::copy_block` takes it.
pub(super) const BLOCK_SIZE: (i32, i32) = (8, 4);

/// The last number [`fresh`] gave.
static LAST: AtomicU64 = AtomicU64::new(0);

/// A number that names one state of some canvas's pixels; no other call gives it again, and
/// it is never 0, which stands for a state that is not named.
pub(super) fn fresh() -> u64 {
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// `v` as an index; a negative one is 0.
fn index(v: i32) -> usize {
    usize::try_from(v).unwrap_or(0)
}

/// Sets the bit of `block` in `bits`, which one bit a block holds; a block past the end is
/// left out.
pub(super) fn mark(bits: &mut [u64], block: usize) {
    if let Some(word) = bits.get_mut(block / 64) {
        *word |= 1 << (block % 64);
    }
}

/// What a reader was told when it last took the changes of a canvas: the canvas, and how
/// many times its changes had been taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen(u64, u64);

/// The blocks of a canvas that may differ from what a reader that [`Seen`] it last holds.
#[derive(Clone, Copy, Debug)]
pub struct Changes<'a> {
    /// Blocks in a row of blocks.
    per_row: usize,
    /// Blocks written or put back since the changes were last taken.
    changed: &'a [u64],
}

impl Changes<'_> {
    /// Whether block `block` of the row of cells `row` may differ: [`BLOCK_CELLS`] cells across,
    /// one row of cells down.
    pub fn block(&self, row: usize, block: usize) -> bool {
        has(self.changed, row * self.per_row + block)
    }

    /// The changed block columns among the first `count` blocks of `row`, in order.
    /// The row and count must be within the canvas's block grid.
    pub fn blocks(self, row: usize, count: usize) -> impl Iterator<Item = usize> {
        let start = row * self.per_row;
        let end = start + count;
        let word = move |base: usize| self.changed.get(base / 64).copied().unwrap_or(u64::MAX);
        let mut base = start / 64 * 64;
        let mut bits = word(base) & (u64::MAX << (start % 64));
        std::iter::from_fn(move || {
            while bits == 0 && base + 64 < end {
                base += 64;
                bits = word(base);
            }
            let at = base + bits.trailing_zeros() as usize;
            if at >= end {
                return None;
            }
            bits &= bits - 1;
            Some(at - start)
        })
    }
}

/// Whether bit `at` of `bits` is set; one past the end counts as set.
fn has(bits: &[u64], at: usize) -> bool {
    bits.get(at / 64)
        .is_none_or(|word| word >> (at % 64) & 1 == 1)
}

/// The blocks of one canvas that were written, and what it was last made equal to.
#[derive(Debug)]
pub(super) struct Track {
    /// Names this tracker among all others.
    id: u64,
    /// Blocks in a row of blocks.
    per_row: usize,
    /// The state of the canvas it was last made equal to, by [`fresh`]; 0 for none.
    matched: u64,
    /// How many times the changes were taken.
    taken: u64,
    /// One bit for each block: written since the canvas was last made equal to `matched`.
    touched: Vec<u64>,
    /// One bit for each block: written as a scratch, to be put back and said to nobody.
    scratch: Vec<u64>,
    /// One bit for each block: written or put back since the changes were last taken; a
    /// superset of `touched` while the canvas has not been put back since.
    changed: Vec<u64>,
}

impl Track {
    /// A tracker for a canvas of `w` x `h` pixels that holds nothing known: every block counts
    /// as written and changed.
    pub(super) fn new(w: i32, h: i32) -> Track {
        let (across, down) = (index(w).div_ceil(BLOCK_W), index(h).div_ceil(BLOCK_H));
        let words = (across * down).div_ceil(64);
        Track {
            id: fresh(),
            per_row: across,
            matched: 0,
            taken: 0,
            touched: vec![u64::MAX; words],
            scratch: vec![0; words],
            changed: vec![u64::MAX; words],
        }
    }

    /// Notes that the pixel at `(x, y)`, on the canvas, was written.
    pub(super) fn touch(&mut self, x: i32, y: i32) {
        let (x, y) = (index(x) / BLOCK_W, index(y) / BLOCK_H);
        self.set(y * self.per_row + x);
    }

    /// Reports an in-picture pixel's block without requiring it to be put back.
    pub(super) fn mark_changed(&mut self, x: i32, y: i32) {
        let block = index(y) / BLOCK_H * self.per_row + index(x) / BLOCK_W;
        if let Some(word) = self.changed.get_mut(block / 64) {
            *word |= 1 << (block % 64);
        }
    }

    /// Notes that the pixels `x0..x1` of row `y`, on the canvas, were written.
    pub(super) fn touch_span(&mut self, y: i32, x0: i32, x1: i32) {
        let row = index(y) / BLOCK_H * self.per_row;
        for block in index(x0) / BLOCK_W..=index(x1 - 1) / BLOCK_W {
            self.set(row + block);
        }
    }

    /// Marks `block` written and changed.
    fn set(&mut self, block: usize) {
        for bits in [&mut self.touched, &mut self.changed] {
            if let Some(word) = bits.get_mut(block / 64) {
                *word |= 1 << (block % 64);
            }
        }
    }

    /// Whether the canvas, last made equal to `base`, can be made equal to it again by
    /// putting back the blocks written.
    pub(super) fn matches(&self, base: u64) -> bool {
        base != 0 && self.matched == base
    }

    /// Records that the whole canvas was made equal to `base`: nothing is written, and every
    /// block is changed for a reader.
    pub(super) fn copied(&mut self, base: u64) {
        self.touched.fill(0);
        self.scratch.fill(0);
        self.changed.fill(u64::MAX);
        self.matched = base;
    }

    /// The blocks written since the canvas was last made equal to `base`, one bit each, when
    /// it was made equal to that; `None` when it was not.
    pub(super) fn written_since(&self, base: u64) -> Option<Vec<u64>> {
        self.matches(base).then(|| self.touched.clone())
    }

    /// Records that the whole canvas was made equal to `base`, the blocks in `differing`
    /// being all that may differ from the state `written_since` reported on: nothing is
    /// written, and a reader is told of those blocks and of the blocks changed already.
    pub(super) fn rebased(&mut self, base: u64, differing: &[u64]) {
        for (changed, bits) in self.changed.iter_mut().zip(differing) {
            *changed |= bits;
        }
        self.touched.fill(0);
        self.scratch.fill(0);
        self.matched = base;
    }

    /// Notes that every block was written as a scratch: it is put back with the others, but
    /// is not changed for a reader, who holds what it is put back to.
    pub(super) fn scratched(&mut self) {
        self.scratch.fill(u64::MAX);
    }

    /// The blocks written, as the pixel `(x, y)` of the top-left of each, which are then
    /// counted as put back: changed for a reader, even if the reader took them as written,
    /// and no longer written.
    pub(super) fn restore(&mut self, mut put: impl FnMut(i32, i32)) {
        let per_row = self.per_row.max(1);
        let coord = |v: usize| i32::try_from(v).unwrap_or(i32::MAX);
        let rows = self.touched.iter_mut().zip(&mut self.scratch);
        for (i, ((touched, scratch), changed)) in rows.zip(&mut self.changed).enumerate() {
            let mut bits = *touched | *scratch;
            while bits != 0 {
                let block = i * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                put(
                    coord(block % per_row * BLOCK_W),
                    coord(block / per_row * BLOCK_H),
                );
            }
            *changed |= *touched;
            *touched = 0;
            *scratch = 0;
        }
    }

    /// The changes for a reader that was last told `seen`; `None` when it holds nothing of
    /// this canvas as it was when it took the changes last.
    pub(super) fn changes(&self, seen: Option<Seen>) -> Option<Changes<'_>> {
        (seen == Some(Seen(self.id, self.taken))).then_some(Changes {
            per_row: self.per_row,
            changed: &self.changed,
        })
    }

    /// Counts the changes as taken: what was changed is now in the reader's memory.
    pub(super) fn take(&mut self) -> Seen {
        self.changed.fill(0);
        self.taken += 1;
        Seen(self.id, self.taken)
    }
}
