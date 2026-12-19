//! Which cells of a frame were written since a terminal last showed it, so that the next
//! frame can be shown from those cells alone.
//!
//! Every code path that writes a frame's words must mark the cells whose word it changed:
//! a cell written without a mark would be missed by the next frame shown from the marks.
//!
//! Must not know: escape sequences, how a frame is drawn.

use super::{Frame, pack};
use std::sync::atomic::{AtomicU64, Ordering};

/// The last serial handed out; 0 is never one, so a partner of 0 pairs with no frame.
static LAST_SERIAL: AtomicU64 = AtomicU64::new(0);

/// A number no other frame in the process has, for telling this frame's lineage apart.
pub(super) fn fresh_serial() -> u64 {
    LAST_SERIAL.fetch_add(1, Ordering::Relaxed) + 1
}

/// One bit for each cell, set by a write that changed the cell's word, and the serial of the
/// frame this one was last settled with. Atomics let a terminal that is handed `&Frame` clear
/// the bits it has taken; a write still goes through `&mut Frame` and costs no atomic
/// instruction.
pub(super) struct Damage {
    bits: Vec<AtomicU64>,
    partner: AtomicU64,
}

impl Damage {
    /// No cell marked, for a frame of `cells` cells.
    pub(super) fn new(cells: usize) -> Damage {
        Damage {
            bits: (0..cells.div_ceil(64)).map(|_| AtomicU64::new(0)).collect(),
            partner: AtomicU64::new(0),
        }
    }

    /// Marks cell `i`; a cell past the end is left out.
    pub(super) fn mark(&mut self, i: usize) {
        if let Some(word) = self.bits.get_mut(i / 64) {
            *word.get_mut() |= 1 << (i % 64);
        }
    }

    /// Unmarks everything and forgets the partner, resized for `cells` cells, reusing the
    /// buffer where it can.
    pub(super) fn reset(&mut self, cells: usize) {
        self.bits.clear();
        self.bits.resize_with(cells.div_ceil(64), Default::default);
        *self.partner.get_mut() = 0;
    }

    /// Unmarks everything and takes `partner`.
    pub(super) fn settle(&self, partner: u64) {
        for word in &self.bits {
            word.store(0, Ordering::Relaxed);
        }
        self.partner.store(partner, Ordering::Relaxed);
    }

    /// Takes `partner` and leaves the marks as they are.
    pub(super) fn pair(&mut self, partner: u64) {
        *self.partner.get_mut() = partner;
    }

    /// The serial of the frame last settled with, 0 for none.
    pub(super) fn partner(&self) -> u64 {
        self.partner.load(Ordering::Relaxed)
    }

    /// The first marked cell at or after `from`, skipping a word of 64 unmarked cells at a time.
    pub(super) fn first_from(&self, from: usize) -> Option<usize> {
        let mut at = from / 64;
        let mut word = self.bits.get(at)?.load(Ordering::Relaxed) & (u64::MAX << (from % 64));
        while word == 0 {
            at += 1;
            word = self.bits.get(at)?.load(Ordering::Relaxed);
        }
        Some(at * 64 + usize::try_from(word.trailing_zeros()).unwrap_or(0))
    }
}

impl Frame {
    /// Whether the cells marked in this frame are exactly those written since `shown`, the
    /// frame a terminal keeps of what is on screen, last matched it. True only when this frame
    /// and `shown` were settled with each other and neither was cloned or changed in size
    /// since: any other frame, or a `shown` that took another frame, answers false.
    pub(crate) fn follows(&self, shown: &Frame) -> bool {
        self.damage.partner() == shown.serial && shown.damage.partner() == self.serial
    }

    /// The first cell at or after index `from`, row by row, that has been written since
    /// this frame was last settled with a terminal's copy.
    pub(crate) fn damaged_from(&self, from: usize) -> Option<usize> {
        self.damage.first_from(from)
    }

    /// Makes `shown` agree with this frame by copying the marked cells' words into it, when
    /// `shown` follows this frame and neither holds an enlarged character. False, with `shown`
    /// as it was, when one does or `shown` does not follow.
    pub(crate) fn copy_damaged_into(&self, shown: &mut Frame) -> bool {
        if !self.follows(shown) || self.has_enlarged() || shown.has_enlarged() {
            return false;
        }
        let width = usize::from(self.cols).max(1);
        let mut from = 0;
        while let Some(i) = self.damaged_from(from) {
            from = i + 1;
            let Some((&word, &old)) = self.words.get(i).zip(shown.words.get(i)) else {
                continue;
            };
            if !pack::is_elsewhere(word) && !pack::is_elsewhere(old) {
                if let Some(slot) = shown.words.get_mut(i) {
                    *slot = word;
                }
            } else if let Some(cell) = self.cell_at(i) {
                // An index into this frame's list means nothing to `shown`, whose own list and
                // counts the write keeps; the cell goes in as a cell.
                let (col, row) = (i % width, i / width);
                shown.set(
                    u16::try_from(col).unwrap_or(u16::MAX),
                    u16::try_from(row).unwrap_or(u16::MAX),
                    cell,
                );
            }
        }
        true
    }

    /// Makes this frame, a terminal's copy, follow no frame, since it was changed other than by
    /// copying the cells a frame marked.
    pub(crate) fn unpair(&mut self) {
        self.damage.pair(0);
    }

    /// Records that `shown` now holds exactly this frame: unmarks every cell and pairs the two,
    /// so that the next frame written into this one can be shown from its marked cells.
    pub(crate) fn settle(&self, shown: &mut Frame) {
        self.damage.settle(shown.serial);
        shown.damage.pair(self.serial);
    }
}

#[cfg(test)]
mod tests;
