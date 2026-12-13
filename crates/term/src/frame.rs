//! The screen as a grid of styled cells: `Rgb`, `Style`, `Cell` and `Frame`.
//!
//! Must not know: escape sequences.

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
/// `clone_from` reuses the target's cell buffer, so keeping the last frame shown costs no
/// allocation per tick.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    cols: u16,
    rows: u16,
    cells: Vec<Cell>,
    /// How many of `cells` are `Scaled`, kept so the diff can tell a frame with no enlarged
    /// character from one that has some without reading every cell.
    enlarged: usize,
}

impl Clone for Frame {
    fn clone(&self) -> Frame {
        Frame {
            cols: self.cols,
            rows: self.rows,
            cells: self.cells.clone(),
            enlarged: self.enlarged,
        }
    }

    // The derived `clone_from` is `*self = source.clone()`, a new grid of a few hundred KB
    // at 272x80 for every frame shown.
    fn clone_from(&mut self, source: &Frame) {
        self.cols = source.cols;
        self.rows = source.rows;
        self.cells.clone_from(&source.cells);
        self.enlarged = source.enlarged;
    }
}

impl Frame {
    /// A frame of `cols` x `rows` cells, each one `fill`.
    pub fn new(cols: u16, rows: u16, fill: Cell) -> Frame {
        Frame {
            cols,
            rows,
            cells: vec![fill; usize::from(cols) * usize::from(rows)],
            enlarged: if is_scaled(&fill) {
                usize::from(cols) * usize::from(rows)
            } else {
                0
            },
        }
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
        self.index(col, row)
            .and_then(|i| self.cells.get(i))
            .copied()
    }

    /// Puts `cell` at (`col`, `row`). Returns false, changing nothing, outside the frame. Not
    /// for cells inside an enlarged character's block; see `Frame`.
    pub fn set(&mut self, col: u16, row: u16, cell: Cell) -> bool {
        let Some(i) = self.index(col, row) else {
            return false;
        };
        let Some(slot) = self.cells.get_mut(i) else {
            return false;
        };
        let was = usize::from(is_scaled(slot));
        self.enlarged = self.enlarged - was + usize::from(is_scaled(&cell));
        *slot = cell;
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
    pub fn cells(&self) -> &[Cell] {
        &self.cells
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
        assert_eq!(f.cells(), &[glyph('.'); 6]);
        assert_eq!(Frame::new(0, 5, glyph('.')).cells(), []);
    }

    #[test]
    fn cells_are_row_major_at_the_corners() {
        let mut frame = Frame::new(3, 2, Cell::Covered);
        for (col, row, ch) in [(0, 0, 'a'), (2, 0, 'b'), (0, 1, 'c'), (2, 1, 'd')] {
            assert!(frame.set(col, row, glyph(ch)));
        }
        let [a, b, c, d] = ['a', 'b', 'c', 'd'].map(glyph);
        let gap = Cell::Covered;
        assert_eq!(frame.cells(), &[a, gap, b, c, gap, d]);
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
    fn put_scaled_writes_the_char_once_and_covers_the_rest_of_its_block() {
        let mut f = Frame::new(4, 3, glyph('.'));
        assert!(f.put_scaled(1, 1, 'a', 2, S));
        let (d, a, c) = (glyph('.'), scaled('a', 2, S), Cell::Covered);
        assert_eq!(f.cells(), &[d, d, d, d, d, a, c, d, d, c, c, d]);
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
        let buffer = target.cells.as_ptr();
        target.clone_from(&source);
        assert_eq!(target, source);
        assert_eq!(target.cells.as_ptr(), buffer, "the cells were reallocated");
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
        assert_eq!(f.cells().iter().filter(|c| **c == glyph('.')).count(), 11);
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
