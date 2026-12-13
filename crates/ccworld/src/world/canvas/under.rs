//! The pixels under the cells that something is later drawn over, kept so that a picture
//! without them can be had again, and a [`Surface`] that reads and writes the picture as if
//! they were still there.
//!
//! Must not know: what is drawn over the cells, the snow, sessions.

use ccworld_term::Rgb;

use super::{Alpha, Canvas, Surface, mix};

#[cfg(test)]
mod tests;

/// Pixels across a cell.
const CELL_W: usize = 2;
/// Pixels down a cell.
const CELL_H: usize = 4;

/// The eight pixels of a cell, a row of two after another.
pub type CellPixels = [Rgb; 8];

/// The pixels of some cells of a picture, as they were before the first thing drawn over them.
/// Cells nothing is drawn over cost one bit.
#[derive(Debug, Default)]
pub struct Under {
    /// Cells across the picture.
    across: usize,
    /// Cells in the picture.
    cells: usize,
    /// One bit per cell, set for a kept one.
    bits: Vec<u64>,
    /// The kept cells and their pixels, in the order they were kept; `order` ranks them once
    /// [`Under::seal`] has run.
    kept: Vec<(u32, CellPixels)>,
    /// For each word of `bits`, how many cells are kept before it, once [`Under::seal`] has run.
    before: Vec<u32>,
    /// For each kept cell by rising cell, its place in `kept`.
    order: Vec<u32>,
}

impl Under {
    /// Forgets every cell and readies for a picture `across` cells wide and `down` high.
    pub fn begin(&mut self, across: usize, down: usize) {
        self.across = across;
        self.cells = across * down;
        self.kept.clear();
        self.bits.clear();
        self.bits.resize(self.cells.div_ceil(64), 0);
    }

    /// Keeps the pixels of cell (`col`, `row`) of `canvas` unless that cell is already kept or
    /// not in the picture: call it before the first drawing over the cell.
    pub fn keep(&mut self, canvas: &Canvas, col: usize, row: usize) {
        let cell = row * self.across + col;
        if col >= self.across || cell >= self.cells {
            return;
        }
        let mask = 1 << (cell % 64);
        if self.bits[cell / 64] & mask != 0 {
            return;
        }
        self.bits[cell / 64] |= mask;
        let px = canvas.cell(col, row).unwrap_or_else(|| {
            let px = std::array::from_fn(|i| canvas.get(spot(col, row, i).0, spot(col, row, i).1));
            px.map(Option::unwrap_or_default)
        });
        self.kept
            .push((u32::try_from(cell).unwrap_or(u32::MAX), px));
    }

    /// Ends the keeping: cells can be looked up from now on, not kept any more.
    pub fn seal(&mut self) {
        self.before.clear();
        let mut total = 0;
        for word in &self.bits {
            self.before.push(total);
            total += word.count_ones();
        }
        // Each cell's place among the kept ones is its rank, so the places are written down
        // in one pass where sorting the cells would compare them about n log n times.
        self.order.clear();
        self.order.resize(self.kept.len(), 0);
        for (i, &(cell, _)) in self.kept.iter().enumerate() {
            let place = self
                .rank(usize::try_from(cell).unwrap_or(0))
                .and_then(|rank| self.order.get_mut(rank));
            if let Some(place) = place {
                *place = u32::try_from(i).unwrap_or(0);
            }
        }
        self.order.shrink_to_fit();
        self.kept.shrink_to_fit();
    }

    /// How many kept cells come before `cell` of the picture, once [`Under::seal`] has run.
    fn rank(&self, cell: usize) -> Option<usize> {
        let word = self.bits.get(cell / 64)?;
        let base = usize::try_from(*self.before.get(cell / 64)?).ok()?;
        let below = (word & ((1 << (cell % 64)) - 1)).count_ones();
        Some(base + usize::try_from(below).ok()?)
    }

    /// The place in `kept` of the cell that holds `cell` of the picture, if it is kept.
    fn slot(&self, cell: usize) -> Option<usize> {
        if self.bits.get(cell / 64)? & (1 << (cell % 64)) == 0 {
            return None;
        }
        usize::try_from(*self.order.get(self.rank(cell)?)?).ok()
    }

    /// Puts the kept pixels of cell (`col`, `row`) onto `canvas`; `false` when the cell is not
    /// kept.
    pub fn restore(&self, canvas: &mut Canvas, col: usize, row: usize) -> bool {
        let Some(slot) = self.slot(row * self.across + col) else {
            return false;
        };
        for (i, &p) in self.kept[slot].1.iter().enumerate() {
            canvas.set(spot(col, row, i).0, spot(col, row, i).1, p);
        }
        true
    }

    /// Where the pixel at (`x`, `y`) is kept: the cell's place in `kept` and the pixel's in the
    /// cell; `None` when its cell is not kept.
    fn at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        let (col, row) = (x / CELL_W, y / CELL_H);
        let slot = self
            .slot(row * self.across + col)
            .filter(|_| col < self.across)?;
        Some((slot, y % CELL_H * CELL_W + x % CELL_W))
    }
}

/// The place in the picture of pixel `i` of cell (`col`, `row`).
fn spot(col: usize, row: usize, i: usize) -> (i32, i32) {
    let (x, y) = (col * CELL_W + i % CELL_W, row * CELL_H + i / CELL_W);
    (i32::try_from(x).unwrap_or(0), i32::try_from(y).unwrap_or(0))
}

/// A picture as it was before the drawing over some cells: the pixels of the kept cells are
/// those of an [`Under`], all others those of the canvas, which no drawing reached. Points are
/// in the picture: a cell is whole there.
pub struct Over<'a> {
    /// The picture, with what was drawn over it.
    canvas: &'a mut Canvas,
    /// The cells that were drawn over, as they were.
    under: &'a mut Under,
}

impl<'a> Over<'a> {
    /// The picture of `canvas` as `under` says it was.
    pub fn new(canvas: &'a mut Canvas, under: &'a mut Under) -> Over<'a> {
        Over { canvas, under }
    }

    /// The kept pixel at (`x`, `y`) for writing, if its cell is kept.
    fn pixel(&mut self, x: i32, y: i32) -> Option<&mut Rgb> {
        let (slot, at) = self.under.at(x, y)?;
        self.under.kept.get_mut(slot)?.1.get_mut(at)
    }
}

impl Surface for Over<'_> {
    fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        match self.under.at(x, y) {
            Some((slot, at)) => self.under.kept.get(slot)?.1.get(at).copied(),
            None => self.canvas.get(x, y),
        }
    }

    fn set(&mut self, x: i32, y: i32, c: Rgb) {
        match self.pixel(x, y) {
            Some(kept) => *kept = c,
            None => self.canvas.set(x, y, c),
        }
    }

    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: Alpha) {
        match self.pixel(x, y) {
            Some(kept) => *kept = mix(*kept, c, a),
            None => self.canvas.blend(x, y, c, a),
        }
    }
}
