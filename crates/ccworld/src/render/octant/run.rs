//! Walks canvas blocks in drawing order and writes the blocks the frame needs.
//!
//! Must not know what the overlaid text says or how the canvas was painted.

use ccworld_term::{Frame, Rgb};

use super::codes::CODES;
use super::{Encoder, TextCell, settle};
use crate::world::canvas::{Canvas, Changes};

impl Encoder {
    /// Encodes the cells of `canvas` into `frame` with the top-left cell at `at`; of the
    /// blocks of `N` cells only those `changes` names, or all of them without `changes`. With
    /// `text`, as [`Encoder::encode_over`] takes it, a block the frame still holds is not
    /// written.
    pub(super) fn run<const N: usize>(
        &mut self,
        canvas: &Canvas,
        frame: &mut Frame,
        at: (u16, u16),
        changes: Option<Changes>,
        mut text: Option<&[TextCell]>,
    ) {
        let (col0, row0) = at;
        let w = usize::try_from(self.size.0).unwrap_or(0);
        let across = w / 2;
        let cols_on = usize::from(frame.cols().saturating_sub(col0)).min(across);
        let rows_on = usize::from(frame.rows().saturating_sub(row0));
        let count = cols_on.div_ceil(N);
        let mut pen = None;
        // The 4 pixel rows of each row of cells are walked as slices: reaching each pixel by
        // its coordinates made this loop a third of a frame's cost.
        let bands = canvas.pixels().chunks_exact((w * 4).max(1));
        let memory = self.px.chunks_exact_mut(across.max(1));
        let memory = memory.zip(self.drawn.chunks_exact_mut(across.max(1)));
        for ((cell_row, band), (pxs, drawn)) in (0..).zip(bands).zip(memory).take(rows_on) {
            let row = row0.saturating_add(u16::try_from(cell_row).unwrap_or(u16::MAX));
            let (r0, rest) = band.split_at(w);
            let (r1, rest) = rest.split_at(w);
            let (r2, r3) = rest.split_at(w);
            let mut changed = changes
                .filter(|_| text.is_some())
                .map(|c| c.blocks(cell_row, count).peekable());
            let mut next = 0;
            while next < count {
                let covered = text
                    .as_mut()
                    .and_then(|text| text_block::<N>(text, cell_row, next));
                let (block, touched) = if let Some(changed) = changed.as_mut() {
                    // Keep the order of the pen updates and visit a block in both sets once.
                    let block = changed
                        .peek()
                        .copied()
                        .unwrap_or(count)
                        .min(covered.unwrap_or(count));
                    if block >= count {
                        break;
                    }
                    (block, changed.next_if_eq(&block).is_some())
                } else {
                    (next, changes.is_none_or(|c| c.block(cell_row, next)))
                };
                next = block + 1;
                let first = block * N;
                let end = first + (cols_on - first).min(N);
                let drawn = &mut drawn[first..end];
                let mut redrawn = false;
                if touched {
                    let at = 2 * first..2 * end;
                    let a = pairs(&r0[at.clone()]);
                    let b = pairs(&r1[at.clone()]);
                    let e = pairs(&r2[at.clone()]);
                    let f = pairs(&r3[at]);
                    let memory = pxs[first..end].iter_mut().zip(drawn.iter_mut());
                    for (((a, b), (e, f)), (seen, d)) in a.zip(b).zip(e.zip(f)).zip(memory) {
                        redrawn |= settle(seen, d, &mut pen, [a, b, e, f]);
                    }
                }
                if text.is_some() && !redrawn && covered != Some(block) {
                    continue;
                }
                let col = col0.saturating_add(u16::try_from(first).unwrap_or(0));
                let cells = drawn
                    .iter()
                    .map(|held| (CODES[usize::from(held.pattern)], held.fg, held.bg));
                frame.set_coded(col, row, cells);
            }
        }
    }
}

/// The next block of row-major text on this row, consuming entries in earlier blocks.
fn text_block<const N: usize>(text: &mut &[TextCell], row: usize, next: usize) -> Option<usize> {
    while let [t, rest @ ..] = *text
        && (usize::from(t.row), usize::from(t.col) / N) < (row, next)
    {
        *text = rest;
    }
    let t = text.first()?;
    (usize::from(t.row) == row).then(|| usize::from(t.col) / N)
}

/// The pixels of a row two by two, as the cells across it take them.
fn pairs(row: &[Rgb]) -> std::slice::Iter<'_, [Rgb; 2]> {
    row.as_chunks().0.iter()
}
