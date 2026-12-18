//! Leaves text alone where the picture under it did not change.
//!
//! Must not know: what the text says, or how the picture was painted.

use ccworld_term::Frame;

use super::{CELLS, Encoder, RowShades, TextCell, put_text};
use crate::text;
use crate::world::canvas::Canvas;

/// The text a frame still shows from the last frame, in row-major order, for the encoder to
/// leave be.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Over<'a> {
    /// The cells written over the picture last frame, a wide glyph's covered one included.
    pub(super) cells: &'a [TextCell],
    /// Whether this frame's text is those cells exactly.
    pub(super) same: bool,
}

impl<'a> Over<'a> {
    /// The text of the last frame, which this frame's text `same` as or not.
    pub(crate) fn new(cells: &'a [TextCell], same: bool) -> Self {
        Self { cells, same }
    }
}

/// A block of a row of cells as the lists of blocks name it.
pub(super) type BlockAt = (u16, u16);

/// The block `col` of `row` is in.
fn block_at(row: usize, col: usize) -> BlockAt {
    let at = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    (at(row), at(col / CELLS))
}

impl Encoder {
    /// Writes each cell of `text` over the picture as [`overlay_sampled_text`] does, but after an
    /// [`Encoder::encode_sampled`] that held the text, only those the frame no longer shows: a
    /// glyph in a block that run wrote, or whose covered cell is in one, and every cell outside
    /// the cells the run walked. After any other run it writes them all.
    ///
    /// [`overlay_sampled_text`]: super::overlay_sampled_text
    pub(crate) fn overlay_held(
        &mut self,
        frame: &mut Frame,
        canvas: &Canvas,
        text: &[TextCell],
        shades: Option<RowShades>,
    ) {
        let held = std::mem::take(&mut self.holding);
        let (across, down) = self.walked;
        let mut next = 0;
        for t in text.iter().filter(|t| !t.ch.is_control()) {
            let (col, row) = (usize::from(t.col), usize::from(t.row));
            if held && col < across && row < down {
                let from = block_at(row, col);
                while self.written.get(next).is_some_and(|&w| w < from) {
                    next += 1;
                }
                let written = self.written.get(next);
                // A glyph's second cell may be in the next block, which the run wrote alone.
                let spills = text::is_wide(t.ch) && written == Some(&block_at(row, col + 1));
                if written != Some(&from) && !spills {
                    continue;
                }
            }
            put_text(frame, canvas, t, shades);
        }
    }
}
