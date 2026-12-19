//! The screen as a grid of styled cells: `Rgb`, `Style`, `Cell` and `Frame`.
//!
//! Must not know: escape sequences.

use std::fmt;

mod damage;
mod kept;
mod pack;
mod run;

pub use pack::{GlyphCode, glyph_code};

/// A 24-bit colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Red, 0 to 255.
    pub r: u8,
    /// Green, 0 to 255.
    pub g: u8,
    /// Blue, 0 to 255.
    pub b: u8,
}

impl Rgb {
    /// The colour with these red, green and blue components.
    pub const fn new(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }
}

/// How one cell is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// The colour of the character.
    pub fg: Rgb,
    /// The colour behind the character.
    pub bg: Rgb,
    /// Whether the character is drawn bold.
    pub bold: bool,
}

/// One character cell of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// A character one cell wide.
    Glyph {
        /// The character.
        ch: char,
        /// Its colours and weight.
        style: Style,
    },
    /// The top-left cell of a character enlarged to a `scale` x `scale` block of cells.
    Scaled {
        /// The character.
        ch: char,
        /// The block's side in cells, 1 to `MAX_SCALE` when made by `Frame::put_scaled`.
        scale: u8,
        /// Its colours and weight.
        style: Style,
    },
    /// A cell inside an enlarged character's block, other than its top-left one, or the right
    /// half of a wide (two-cell) char, whose `Glyph` sits just left of it and never in the last
    /// column. The diff never writes to it.
    Covered,
}

/// The largest side `Frame::put_scaled` gives a block; kitty's text sizing accepts 1 to 7.
pub const MAX_SCALE: u8 = 7;

/// A `cols` x `rows` grid of cells, the whole picture for one moment.
///
/// An enlarged character is one `Scaled` cell plus the `Covered` rest of its block, and the
/// terminal erases it whole when any of its cells is written. So a block is drawn whole, by
/// `put_scaled`, into each frame that shows it. Writing into a block with `set`, or
/// overlapping one `put_scaled` with another, is the caller's bug: `Frame` does not repair
/// it. Each write replaces just the cells it names, so a `Covered` cell written by `set`
/// becomes that cell while the block's `Scaled` origin keeps its scale.
///
/// A cell takes 8 bytes (see `pack`). The few that do not fit, enlarged characters and
/// characters far from the Latin, box and octant ranges, are kept in a list the frame carries.
///
/// `clone_from` reuses the target's buffers, so keeping the last frame shown costs no
/// allocation per tick.
pub struct Frame {
    cols: u16,
    rows: u16,
    words: Vec<u64>,
    /// The cells whose words point here; empty when none do. An entry stays after the cell
    /// that used it is overwritten, until none is left or the list is rebuilt (see `kept`).
    elsewhere: Vec<Cell>,
    /// How many of `words` point into `elsewhere`.
    kept: usize,
    /// How many of `words` are `Scaled` cells, kept so the diff can tell a frame with no
    /// enlarged character from one that has some without reading every cell.
    enlarged: usize,
    /// Which cells were written since a terminal last showed this frame (see `damage`).
    damage: damage::Damage,
    /// Tells this frame from every other, so that a terminal's copy can say whose cells it
    /// follows; a clone is another frame and gets its own.
    serial: u64,
}

impl Clone for Frame {
    fn clone(&self) -> Frame {
        Frame {
            cols: self.cols,
            rows: self.rows,
            words: self.words.clone(),
            elsewhere: self.elsewhere.clone(),
            kept: self.kept,
            enlarged: self.enlarged,
            damage: damage::Damage::new(self.words.len()),
            serial: damage::fresh_serial(),
        }
    }

    // The derived `clone_from` is `*self = source.clone()`, a new grid of a few hundred KB
    // at 272x80 for every frame shown.
    fn clone_from(&mut self, source: &Frame) {
        self.cols = source.cols;
        self.rows = source.rows;
        self.words.clone_from(&source.words);
        self.elsewhere.clone_from(&source.elsewhere);
        self.kept = source.kept;
        self.enlarged = source.enlarged;
        self.damage.reset(self.words.len());
        self.serial = damage::fresh_serial();
    }
}

impl PartialEq for Frame {
    fn eq(&self, other: &Frame) -> bool {
        (self.cols, self.rows) == (other.cols, other.rows)
            && (0..self.words.len()).all(|i| self.same_at(other, i))
    }
}

impl Eq for Frame {}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .field("cells", &self.cells().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl Frame {
    /// A frame of `cols` x `rows` cells, each one `fill`.
    pub fn new(cols: u16, rows: u16, fill: Cell) -> Frame {
        let n = usize::from(cols) * usize::from(rows);
        let mut frame = Frame {
            cols,
            rows,
            words: Vec::new(),
            elsewhere: Vec::new(),
            kept: 0,
            enlarged: 0,
            damage: damage::Damage::new(n),
            serial: damage::fresh_serial(),
        };
        let word = frame.keep(fill);
        frame.words = vec![word; n];
        // Every cell shares the one entry.
        frame.kept = if frame.elsewhere.is_empty() { 0 } else { n };
        frame.enlarged = if is_scaled(&fill) { n } else { 0 };
        frame
    }

    /// Whether any cell is `Scaled`.
    pub fn has_enlarged(&self) -> bool {
        self.enlarged > 0
    }

    /// The width in cells.
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// The height in cells.
    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// The cell at (`col`, `row`), counted from 0 at the top left; `None` outside the frame.
    pub fn get(&self, col: u16, row: u16) -> Option<Cell> {
        self.index(col, row).and_then(|i| self.cell_at(i))
    }

    /// Puts `cell` at (`col`, `row`). Returns false, changing nothing, outside the frame. Not
    /// for cells inside an enlarged character's block; see `Frame`.
    pub fn set(&mut self, col: u16, row: u16, cell: Cell) -> bool {
        let Some(i) = self.index(col, row).filter(|&i| i < self.words.len()) else {
            return false;
        };
        // An enlarged cell is always kept elsewhere, so the other cells are not looked into.
        if let Some(old) = self.words.get(i).filter(|&&w| pack::is_elsewhere(w)) {
            self.kept -= 1;
            if is_scaled(&self.cell_of(*old).unwrap_or(Cell::Covered)) {
                self.enlarged -= 1;
            }
        }
        let word = self.keep(cell);
        if pack::is_elsewhere(word) {
            self.kept += 1;
        }
        self.enlarged += usize::from(is_scaled(&cell));
        if self.kept == 0 {
            self.elsewhere.clear();
        }
        if let Some(slot) = self.words.get_mut(i).filter(|slot| **slot != word) {
            *slot = word;
            self.damage.mark(i);
        }
        self.compact_if_long();
        true
    }

    /// Puts `ch` enlarged to `scale` x `scale` cells with its top-left cell at (`col`, `row`):
    /// that cell becomes `Scaled` and the rest of the block `Covered`. A `scale` above
    /// `MAX_SCALE` is lowered to it. Returns false, changing nothing, when `scale` is 0 or the
    /// block does not fit inside the frame. The block must not overlap another; see `Frame`.
    pub fn put_scaled(&mut self, col: u16, row: u16, ch: char, scale: u8, style: Style) -> bool {
        let scale = scale.min(MAX_SCALE);
        let side = u32::from(scale);
        let fits = |start: u16, len: u16| u32::from(start) + side <= u32::from(len);
        if scale == 0 || !fits(col, self.cols) || !fits(row, self.rows) {
            return false;
        }
        let side = u16::from(scale);
        for r in row..row + side {
            for c in col..col + side {
                self.set(c, r, Cell::Covered);
            }
        }
        self.set(col, row, Cell::Scaled { ch, scale, style })
    }

    /// Every cell, row by row from the top, each row left to right.
    pub fn cells(&self) -> impl ExactSizeIterator<Item = Cell> + '_ {
        self.words
            .iter()
            .map(|&w| self.cell_of(w).unwrap_or(Cell::Covered))
    }

    /// The cell at index `i`, row by row from the top; `None` past the end.
    pub(crate) fn cell_at(&self, i: usize) -> Option<Cell> {
        self.words.get(i).and_then(|&w| self.cell_of(w))
    }

    /// The words of the cells, which say the same as the cells where `has_kept` is false.
    pub(crate) fn words(&self) -> &[u64] {
        &self.words
    }

    /// Whether some cell, an enlarged one or a char far from the Latin, box and octant
    /// ranges, is in the list the frame carries and not in its own word.
    pub fn has_kept(&self) -> bool {
        self.kept > 0
    }

    /// Whether cell `i` of this frame and of `other`, which has the same size, are the same.
    pub(crate) fn same_at(&self, other: &Frame, i: usize) -> bool {
        match (self.words.get(i), other.words.get(i)) {
            (Some(a), Some(b)) if !pack::is_elsewhere(*a) && !pack::is_elsewhere(*b) => a == b,
            _ => self.cell_at(i) == other.cell_at(i),
        }
    }

    fn cell_of(&self, word: u64) -> Option<Cell> {
        if pack::is_elsewhere(word) {
            self.elsewhere.get(pack::index_of(word)).copied()
        } else {
            pack::unpack(word)
        }
    }

    /// The word for `cell`, put in `elsewhere` when it does not fit.
    fn keep(&mut self, cell: Cell) -> u64 {
        pack::pack(&cell).unwrap_or_else(|| {
            self.elsewhere.push(cell);
            pack::elsewhere(self.elsewhere.len() - 1)
        })
    }

    fn index(&self, col: u16, row: u16) -> Option<usize> {
        (col < self.cols && row < self.rows)
            .then(|| usize::from(row) * usize::from(self.cols) + usize::from(col))
    }
}

fn is_scaled(cell: &Cell) -> bool {
    matches!(cell, Cell::Scaled { .. })
}

#[cfg(test)]
mod tests {
    use super::{Cell, Frame, Rgb, Style};

    fn all(f: &Frame) -> Vec<Cell> {
        f.cells().collect()
    }

    const S: Style = Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(4, 5, 6),
        bold: true,
    };

    fn glyph(ch: char) -> Cell {
        Cell::Glyph { ch, style: S }
    }

    fn scaled(ch: char, scale: u8, style: Style) -> Cell {
        Cell::Scaled { ch, scale, style }
    }

    #[test]
    fn new_puts_each_component_in_its_own_field() {
        let c = Rgb::new(1, 2, 3);
        assert_eq!((c.r, c.g, c.b), (1, 2, 3));
    }

    #[test]
    fn new_fills_every_cell_and_keeps_its_size() {
        let f = Frame::new(3, 2, glyph('.'));
        assert_eq!((f.cols(), f.rows()), (3, 2));
        assert_eq!(all(&f), &[glyph('.'); 6]);
        assert_eq!(all(&Frame::new(0, 5, glyph('.'))), []);
    }

    #[test]
    fn cells_are_row_major_at_the_corners() {
        let mut frame = Frame::new(3, 2, Cell::Covered);
        for (col, row, ch) in [(0, 0, 'a'), (2, 0, 'b'), (0, 1, 'c'), (2, 1, 'd')] {
            assert!(frame.set(col, row, glyph(ch)));
        }
        let [a, b, c, d] = ['a', 'b', 'c', 'd'].map(glyph);
        let gap = Cell::Covered;
        assert_eq!(all(&frame), &[a, gap, b, c, gap, d]);
        assert_eq!((frame.get(2, 0), frame.get(0, 1)), (Some(b), Some(c)));
    }

    #[test]
    fn the_last_cell_is_inside_and_one_past_is_outside() {
        let mut f = Frame::new(3, 2, glyph('.'));
        let before = f.clone();
        assert_eq!(f.get(2, 1), Some(glyph('.')));
        assert_eq!((f.get(3, 1), f.get(2, 2)), (None, None));
        assert!(!f.set(3, 1, glyph('y')));
        assert!(!f.set(3, 0, glyph('y')));
        assert!(!f.set(0, 2, glyph('y')));
        assert!(!f.set(u16::MAX, u16::MAX, glyph('y')));
        assert_eq!(f, before);
    }

    #[test]
    fn has_kept_says_whether_any_cell_is_out_of_its_word() {
        let mut f = Frame::new(2, 1, glyph('港'));
        assert!(f.has_kept());
        f.set(0, 0, glyph('a'));
        assert!(f.has_kept());
        f.set(1, 0, glyph('b'));
        assert!(!f.has_kept());
    }

    #[test]
    fn put_scaled_writes_the_char_once_and_covers_the_rest_of_its_block() {
        let mut f = Frame::new(4, 3, glyph('.'));
        assert!(f.put_scaled(1, 1, 'a', 2, S));
        let (d, a, c) = (glyph('.'), scaled('a', 2, S), Cell::Covered);
        assert_eq!(all(&f), &[d, d, d, d, d, a, c, d, d, c, c, d]);
    }

    #[test]
    fn put_scaled_writes_nothing_when_the_block_does_not_fit_or_scale_is_zero() {
        let mut f = Frame::new(4, 3, glyph('.'));
        let before = f.clone();
        assert!(!f.put_scaled(3, 2, 'a', 2, S));
        assert!(!f.put_scaled(3, 0, 'a', 2, S));
        assert!(!f.put_scaled(0, 2, 'a', 2, S));
        assert!(!f.put_scaled(0, 1, 'a', 3, S));
        assert!(!f.put_scaled(u16::MAX, u16::MAX, 'a', u8::MAX, S));
        assert!(!f.put_scaled(1, 1, 'a', 0, S));
        assert_eq!(f, before);
    }

    #[test]
    fn put_scaled_fits_a_block_that_reaches_both_edges() {
        let mut f = Frame::new(4, 3, glyph('.'));
        assert!(f.put_scaled(2, 1, 'z', 2, S));
        assert_eq!(f.get(3, 2), Some(Cell::Covered));
        assert!(f.put_scaled(0, 0, 'q', 3, S));
        assert_eq!(f.get(2, 2), Some(Cell::Covered));
    }

    #[test]
    fn put_scaled_clamps_the_scale_to_seven() {
        let mut f = Frame::new(8, 8, glyph('.'));
        assert!(f.put_scaled(0, 0, 'a', u8::MAX, S));
        assert_eq!(f.get(0, 0), Some(scaled('a', 7, S)));
        assert_eq!(f.get(6, 6), Some(Cell::Covered));
        assert_eq!(
            (f.get(7, 0), f.get(0, 7)),
            (Some(glyph('.')), Some(glyph('.')))
        );
        assert!(f.put_scaled(1, 1, 'b', 8, S));
        assert_eq!(f.get(1, 1), Some(scaled('b', 7, S)));
    }

    #[test]
    fn clone_from_copies_the_frame_into_the_buffer_already_there() {
        let mut source = Frame::new(4, 3, glyph('.'));
        assert!(source.put_scaled(1, 1, 'a', 2, S));
        let mut target = Frame::new(4, 3, glyph('x'));
        let buffer = target.words.as_ptr();
        target.clone_from(&source);
        assert_eq!(target, source);
        assert_eq!(target.words.as_ptr(), buffer, "the cells were reallocated");
        assert_eq!(source.clone(), source);
    }

    #[test]
    fn clone_from_a_frame_of_another_size_takes_its_size() {
        let source = Frame::new(5, 2, glyph('s'));
        let mut target = Frame::new(2, 4, glyph('t'));
        target.clone_from(&source);
        assert_eq!((target.cols(), target.rows()), (5, 2));
        assert_eq!(target, source);
    }

    #[test]
    fn put_scaled_at_scale_one_covers_nothing() {
        let mut f = Frame::new(4, 3, glyph('.'));
        assert!(f.put_scaled(3, 2, 'a', 1, S));
        assert_eq!(f.get(3, 2), Some(scaled('a', 1, S)));
        assert_eq!(f.cells().filter(|c| *c == glyph('.')).count(), 11);
    }

    #[test]
    fn has_enlarged_follows_every_way_a_scaled_cell_comes_and_goes() {
        let mut f = Frame::new(4, 3, glyph('.'));
        assert!(!f.has_enlarged());
        assert!(f.put_scaled(0, 0, 'a', 2, S));
        assert!(f.has_enlarged());
        assert!(f.clone().has_enlarged());
        let mut other = Frame::new(4, 3, glyph('.'));
        other.clone_from(&f);
        assert!(other.has_enlarged());
        f.set(0, 0, glyph('b'));
        assert!(!f.has_enlarged());
        assert!(!f.set(9, 9, scaled('c', 1, S)));
        assert!(!f.has_enlarged());
        f.set(1, 1, scaled('c', 1, S));
        f.set(2, 1, scaled('d', 1, S));
        f.set(1, 1, scaled('e', 1, S));
        f.set(2, 1, glyph('x'));
        assert!(f.has_enlarged());
        f.set(1, 1, Cell::Covered);
        assert!(!f.has_enlarged());
        assert!(Frame::new(2, 2, scaled('f', 1, S)).has_enlarged());
        assert!(!Frame::new(0, 0, scaled('f', 1, S)).has_enlarged());
    }
}
