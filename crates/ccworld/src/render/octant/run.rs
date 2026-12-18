//! Walks canvas blocks in drawing order and writes the blocks the frame needs.
//!
//! Must not know what the overlaid text says or how the canvas was painted.

use ccworld_term::{Frame, Rgb};

use super::codes::CODES;
use super::hold::Over;
use super::{Encoder, MOVED, REDRAWN, RowShades, TextCell, settle_tinted};
use crate::world::canvas::{Canvas, Changes};

impl Encoder {
    /// Encodes the cells of `canvas` into `frame` with the top-left cell at `at`; of the
    /// blocks of `N` cells only those `changes` names, or all of them without `changes`. With
    /// `text`, as [`Encoder::encode_over`] takes it, a block the frame still holds is not
    /// written, and neither is one that holds text when the text is the last frame's and no
    /// pixel of the block changed: the blocks that are written are listed for
    /// [`Encoder::overlay_held`].
    pub(super) fn run<const N: usize>(
        &mut self,
        canvas: &Canvas,
        frame: &mut Frame,
        at: (u16, u16),
        changes: Option<Changes>,
        text: Option<Over<'_>>,
        shades: Option<RowShades>,
    ) {
        let (col0, row0) = at;
        let hold = text.is_some_and(|over| over.same);
        let mut text: Option<&[TextCell]> = text.map(|over| over.cells);
        let pixel_width = usize::try_from(self.size.0).unwrap_or(0);
        let across = pixel_width / 2;
        let cols_on = usize::from(frame.cols().saturating_sub(col0)).min(across);
        let rows_on = usize::from(frame.rows().saturating_sub(row0));
        let count = cols_on.div_ceil(N);
        let mut pen = None;
        let written = &mut self.written;
        written.clear();
        self.holding = hold;
        // The 4 pixel rows of each row of cells are walked as slices: reaching each pixel by
        // its coordinates made this loop a third of a frame's cost.
        let bands = canvas.pixels().chunks_exact((pixel_width * 4).max(1));
        let memory = self.px.chunks_exact_mut(across.max(1));
        let memory = memory.zip(self.drawn.chunks_exact_mut(across.max(1)));
        for ((cell_row, band), (pxs, drawn)) in (0..).zip(bands).zip(memory).take(rows_on) {
            let row = row0.saturating_add(u16::try_from(cell_row).unwrap_or(u16::MAX));
            let tint = shades.and_then(|bands| bands.at(cell_row));
            let (top_row, rest) = band.split_at(pixel_width);
            let (upper_middle_row, rest) = rest.split_at(pixel_width);
            let (lower_middle_row, bottom_row) = rest.split_at(pixel_width);
            let mut changed_blocks = changes
                .filter(|_| text.is_some())
                .map(|c| c.blocks(cell_row, count).peekable());
            let mut next = 0;
            while next < count {
                let covered = text
                    .as_mut()
                    .and_then(|text| text_block::<N>(text, cell_row, next));
                let (block, touched) = if let Some(changed_blocks) = changed_blocks.as_mut() {
                    // Keep the order of the pen updates and visit a block in both sets once.
                    let block = changed_blocks
                        .peek()
                        .copied()
                        .unwrap_or(count)
                        .min(covered.unwrap_or(count));
                    if block >= count {
                        break;
                    }
                    (block, changed_blocks.next_if_eq(&block).is_some())
                } else {
                    (next, changes.is_none_or(|c| c.block(cell_row, next)))
                };
                next = block + 1;
                let first = block * N;
                let end = first + (cols_on - first).min(N);
                let drawn = &mut drawn[first..end];
                let mut flags = 0;
                if touched {
                    let at = 2 * first..2 * end;
                    let top_pairs = pairs(&top_row[at.clone()]);
                    let upper_middle_pairs = pairs(&upper_middle_row[at.clone()]);
                    let lower_middle_pairs = pairs(&lower_middle_row[at.clone()]);
                    let bottom_pairs = pairs(&bottom_row[at]);
                    let memory = pxs[first..end].iter_mut().zip(drawn.iter_mut());
                    for (((top, upper_middle), (lower_middle, bottom)), (seen, drawn_cell)) in
                        top_pairs
                            .zip(upper_middle_pairs)
                            .zip(lower_middle_pairs.zip(bottom_pairs))
                            .zip(memory)
                    {
                        flags |= settle_tinted(
                            seen,
                            drawn_cell,
                            &mut pen,
                            [top, upper_middle, lower_middle, bottom],
                            tint,
                        );
                    }
                }
                if text.is_some() && flags & REDRAWN == 0 && covered != Some(block) {
                    continue;
                }
                if hold && covered == Some(block) {
                    if flags & MOVED == 0 {
                        continue;
                    }
                    written.push((row, u16::try_from(block).unwrap_or(u16::MAX)));
                }
                let col = col0.saturating_add(u16::try_from(first).unwrap_or(0));
                let cells = drawn
                    .iter()
                    .map(|held| (CODES[usize::from(held.pattern)], held.fg, held.bg));
                frame.set_coded(col, row, cells);
            }
        }
        self.walked = (cols_on, rows_on.min(self.px.len() / across.max(1)));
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
