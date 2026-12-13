//! The diff as it was before it stopped making frame-sized lists, kept whole so that a test can
//! hold the current one to the same bytes for every input.

use crate::Caps;
use crate::diff::{Pen, SYNC_BEGIN, SYNC_END};
use crate::frame::{Cell, Frame};

/// The writer that listed every cell it would write, one `bool` a cell.
pub(super) fn diff(prev: Option<&Frame>, next: &Frame, caps: Caps, out: &mut Vec<u8>) -> usize {
    let start = out.len();
    out.extend_from_slice(SYNC_BEGIN);
    let same_size = |p: &&Frame| (p.cols(), p.rows()) == (next.cols(), next.rows());
    let same = prev.filter(same_size);
    let write = if let Some(prev) = same {
        to_write(prev, next)
    } else {
        out.extend_from_slice(b"\x1b[0m\x1b[2J");
        vec![true; next.cells().len()]
    };
    let mut pen = Pen {
        caps,
        cols: u32::from(next.cols()),
        rows: u32::from(next.rows()),
        at: None,
        style: None,
        out,
    };
    let mut written = 0;
    let width = usize::from(next.cols()).max(1);
    let cells = cells_of(next);
    let lines = cells.chunks(width).zip(write.chunks(width));
    for (row, (cells, wanted)) in (0..).zip(lines) {
        let after = cells.iter().skip(1).map(Some).chain([None]);
        for (col, ((&cell, &w), after)) in (0..).zip(cells.iter().zip(wanted).zip(after)) {
            if w && pen.cell(col, row, cell) {
                written += 1;
                if matches!(cell, Cell::Glyph { .. }) && after == Some(&Cell::Covered) {
                    pen.at = None;
                }
            }
        }
    }
    if written == 0 && same.is_some() {
        out.truncate(start);
        return 0;
    }
    out.extend_from_slice(SYNC_END);
    written
}

/// Which cells of `next` to write over a screen showing `prev` of the same size, by index.
///
/// kitty erases an enlarged character whole when any cell of its block is written, so a write
/// into an old block brings back every cell of that block, and a change anywhere in a new
/// block rewrites its `Scaled` cell, whose own write may land in further old blocks and paints
/// over any glyph inside its own.
pub(super) fn to_write(prev: &Frame, next: &Frame) -> Vec<bool> {
    let (old, new) = (owners(prev), owners(next));
    let (prev_cells, next_cells) = (cells_of(prev), cells_of(next));
    let mut write = vec![false; next_cells.len()];
    let mut erased = vec![false; next_cells.len()];
    let mut pending: Vec<usize> = (0..next_cells.len())
        .filter(|&i| prev_cells.get(i) != next_cells.get(i))
        .collect();
    while let Some(i) = pending.pop() {
        let own = (next_cells.get(i) != Some(&Cell::Covered)).then_some(i);
        let owner = new.get(i).copied().flatten();
        for t in own.into_iter().chain(owner) {
            if write.get(t) != Some(&false) {
                continue;
            }
            write[t] = true;
            for p in area(next, t) {
                // A glyph the frame put inside the block is painted over, so it is due again.
                pending.push(p);
                if let Some(o) = old.get(p).copied().flatten()
                    && erased.get(o) == Some(&false)
                {
                    erased[o] = true;
                    pending.extend(area(prev, o));
                }
            }
        }
    }
    write
}

/// For each index of `f`, the index of the `Scaled` cell whose block covers it, if any.
fn owners(f: &Frame) -> Vec<Option<usize>> {
    let mut owner = vec![None; f.cells().len()];
    for (i, cell) in f.cells().enumerate() {
        if matches!(cell, Cell::Scaled { .. }) {
            for p in area(f, i) {
                owner[p] = Some(i);
            }
        }
    }
    owner
}

/// The indexes a write of cell `i` of `f` paints: its block, clipped to the frame, for a
/// `Scaled` cell, else just `i`.
fn area(f: &Frame, i: usize) -> impl Iterator<Item = usize> {
    let (cols, rows) = (usize::from(f.cols()), usize::from(f.rows()));
    let side = match f.cell_at(i) {
        Some(Cell::Scaled { scale, .. }) => usize::from(scale),
        _ => 1,
    };
    let (row, col) = (i / cols.max(1), i % cols.max(1));
    (row..(row + side).min(rows))
        .flat_map(move |r| (col..(col + side).min(cols)).map(move |c| r * cols + c))
}

fn cells_of(f: &Frame) -> Vec<Cell> {
    f.cells().collect()
}
