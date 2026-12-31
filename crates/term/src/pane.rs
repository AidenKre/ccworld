//! Another window's screen as ccworld may draw it: cells with colours, made from the text
//! kitty's `get-text` answers. The text is whatever a program in that window printed, so it
//! is untrusted: of its escape sequences only colours, a few attributes and the cursor are
//! read, every other sequence and control character is dropped, and every character that
//! comes out is one whose width is certain (`chars`).
//!
//! A screen holds what a person's session printed, so it is never formatted whole: `Debug`
//! shows its size alone.
//!
//! Must not know: the app's types, sockets, or how the text was asked for.

use std::collections::VecDeque;
use std::fmt;

use crate::Rgb;

mod chars;
mod image;
mod sgr;
#[cfg(test)]
mod tests;

use chars::{Shown, shown};
pub use image::{IMAGE_CELL, MAX_IMAGES, PaneImage};

/// The most rows kept of one screen; the oldest are dropped.
pub const MAX_ROWS: usize = 500;
/// The most cells kept of one row; the rest of it is dropped.
pub const MAX_COLS: usize = 1000;

/// A colour as the other program chose it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PaneColor {
    /// The terminal's own foreground or background.
    #[default]
    Default,
    /// One of the 256 numbered colours.
    Indexed(u8),
    /// A colour given in full.
    Rgb(Rgb),
}

/// How one cell of the other window is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PaneStyle {
    /// The colour of the character.
    pub fg: PaneColor,
    /// The colour behind it.
    pub bg: PaneColor,
    /// Drawn bold.
    pub bold: bool,
    /// Drawn faint.
    pub dim: bool,
    /// Foreground and background swapped.
    pub reverse: bool,
}

/// One cell of the other window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PaneCell {
    /// The character, never a control character; `None` for the right half of the two-cell
    /// character just before, and [`IMAGE_CELL`] for a cell of one of
    /// [`ScreenText::images`].
    pub ch: Option<char>,
    /// Its colours and weight.
    pub style: PaneStyle,
}

/// The screen of another window.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct ScreenText {
    /// The rows from the top, each at most [`MAX_COLS`] cells; trailing cells may be absent.
    pub rows: Vec<Vec<PaneCell>>,
    /// Where `rows` shows images, as rectangles in reading order, at most [`MAX_IMAGES`].
    pub images: Vec<PaneImage>,
    /// The cursor as (column, row) counted from 0 into `rows`; `None` while it is hidden.
    pub cursor: Option<(usize, usize)>,
    /// Which window this is: a number that changes whenever the reader binds to a window
    /// anew. Keys are sent with the number of the screen the person sees, and reach no other.
    pub window: u64,
    /// Whether the window is on the alternate screen, where the program in it, and not the
    /// terminal, holds what has scrolled away and can be asked for it.
    pub scrolls: bool,
    /// The ticket of the latest scroll step ([`crate::Terminal::scroll_screen`]) that this was
    /// read after, long enough after for the program to have drawn it; 0 before any.
    pub after: u64,
}

impl fmt::Debug for ScreenText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScreenText")
            .field("rows", &self.rows.len())
            .field("window", &self.window)
            .finish_non_exhaustive()
    }
}

/// The rows as they are filled.
#[derive(Default)]
struct Grid {
    rows: VecDeque<(Vec<PaneCell>, Vec<image::Run>)>,
    row: Vec<PaneCell>,
    /// The image cells of `row`.
    runs: Vec<image::Run>,
    /// Rows dropped off the top.
    gone: usize,
}

impl Grid {
    fn end_row(&mut self) {
        let row = std::mem::take(&mut self.row);
        self.rows.push_back((row, std::mem::take(&mut self.runs)));
        if self.rows.len() > MAX_ROWS {
            self.rows.pop_front();
            self.gone += 1;
        }
    }

    fn put(&mut self, ch: Option<char>, style: PaneStyle) {
        if self.row.len() < MAX_COLS {
            self.row.push(PaneCell { ch, style });
        }
    }

    /// A cell of an image, named by its foreground and underline colour, with the marks that
    /// came after it.
    fn image(&mut self, style: PaneStyle, placement: PaneColor, marks: [Option<u16>; 3]) {
        if self.row.len() < MAX_COLS {
            let id = (style.fg, placement);
            image::add(&mut self.runs, self.row.len(), id, marks);
            self.put(Some(IMAGE_CELL), style);
        }
    }

    fn char(&mut self, c: char, style: PaneStyle) {
        match shown(c) {
            Shown::Nothing => {}
            Shown::One(c) => self.put(Some(c), style),
            // A two-cell character is never split at the last column.
            Shown::Two(c) if self.row.len() + 2 <= MAX_COLS => {
                self.put(Some(c), style);
                self.put(None, style);
            }
            Shown::Two(_) => self.put(Some(' '), style),
            Shown::Unknown(cells) => {
                self.put(Some('?'), style);
                if cells == 2 {
                    self.put(Some(' '), style);
                }
            }
        }
    }
}

/// Reads `text` as kitty writes a screen with `ansi`, `cursor` and `wrap_markers`: every
/// row ends in a carriage return, a newline after it where the line did not wrap. Anything
/// else, cut off or hostile, gives some screen and never fails.
pub fn parse_screen(text: &str, window: u64) -> ScreenText {
    let mut grid = Grid::default();
    let mut style = PaneStyle::default();
    // The underline colour, which names an image's placement and is otherwise not drawn.
    let mut underline = PaneColor::Default;
    let mut cursor = (None, false);
    let mut after_return = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let returned = std::mem::take(&mut after_return);
        match c {
            '\x1b' => {
                sgr::sequence(&mut chars, &mut style, &mut underline, &mut cursor);
                after_return = returned;
            }
            '\r' => {
                grid.end_row();
                after_return = true;
            }
            '\n' if returned => {}
            '\n' => grid.end_row(),
            '\t' => {
                for _ in 0..8 - grid.row.len() % 8 {
                    grid.put(Some(' '), style);
                }
            }
            // U+FE0F makes the symbol before it an emoji, which takes two cells.
            '\u{fe0f}' => {
                if grid
                    .row
                    .last()
                    .is_some_and(|c| c.ch.is_some_and(|c| c > '\u{2000}' && c != IMAGE_CELL))
                {
                    grid.put(Some(' '), style);
                }
            }
            IMAGE_CELL => {
                let mut marks = std::iter::from_fn(|| chars.next_if(|&c| image::mark(c).is_some()))
                    .filter_map(image::mark);
                let first = [marks.next(), marks.next(), marks.next()];
                // Any further mark is part of the same cell.
                marks.for_each(drop);
                grid.image(style, underline, first);
            }
            c => grid.char(c, style),
        }
    }
    if !grid.row.is_empty() {
        grid.end_row();
    }
    let (at, visible) = cursor;
    let cursor = at
        .filter(|_| visible)
        .and_then(|(col, row): (usize, usize)| Some((col, row.checked_sub(grid.gone)?)));
    let images = image::rectangles(grid.rows.iter().map(|row| row.1.as_slice()));
    ScreenText {
        rows: grid.rows.into_iter().map(|row| row.0).collect(),
        images,
        cursor,
        window,
        scrolls: false,
        after: 0,
    }
}
