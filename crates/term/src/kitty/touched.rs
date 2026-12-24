//! Showing a frame from the cells that changed, on the terminal the Kitty adapter drives.
//!
//! Must not know: how the cells came to differ, or anything outside this adapter.

use std::io;
use std::sync::atomic::Ordering;

use super::Kitty;
use crate::diff::diff_cells;
use crate::{Frame, PresentStats, Terminal};

/// Writes `frame` as [`Terminal::present`] would, given that it differs from the frame shown
/// last in `cells` alone; shows it whole where that cannot be taken on trust.
pub(super) fn present(kitty: &mut Kitty, frame: &Frame, cells: &[(u16, u16)]) -> io::Result<()> {
    // A skipped frame left changes that `cells` do not name; `present` also tells a failure.
    let whole = kitty.behind || !kitty.idle() || kitty.out.has_failed();
    if whole || kitty.dirty.load(Ordering::SeqCst) {
        return kitty.present(frame);
    }
    kitty.buf.clear();
    let wrote = kitty
        .prev
        .as_ref()
        .and_then(|prev| diff_cells(prev, frame, cells, kitty.caps, &mut kitty.buf));
    let Some(count) = wrote else {
        return kitty.present(frame);
    };
    kitty.plain.fit(&mut kitty.buf);
    let size = kitty.cell_pixels();
    kitty.images.append(false, size, &mut kitty.buf);
    kitty.last = PresentStats {
        bytes: kitty.buf.len() as u64,
        cells: count as u64,
    };
    if kitty.buf.is_empty() {
        return Ok(());
    }
    let written = kitty.out.hand(&mut kitty.buf, false);
    match (&written, &mut kitty.prev) {
        (Ok(()), Some(prev)) => {
            // The copy now matches this frame; it stays settled with the frame it was settled
            // with only when that is this one.
            if !frame.follows(prev) {
                prev.unpair();
            }
            for &(col, row) in cells {
                if let Some(cell) = frame.get(col, row) {
                    prev.set(col, row, cell);
                }
            }
        }
        _ => kitty.prev = None,
    }
    written
}
