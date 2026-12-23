//! A picture in the harbour's own pixels, two across a cell and four down it, and how it
//! becomes device pixels for cells of one size (docs/decisions/0183).
//!
//! Must not know: what a picture shows, or how it reaches the terminal.

#[cfg(test)]
mod tests;

/// A picture in picture pixels: a cell is two of them across and four down. The terminal
/// never scales it: it is sent enlarged to the cells' own size.
#[derive(Debug, PartialEq, Eq)]
pub struct Picture {
    /// Width in picture pixels.
    pub width: u16,
    /// Height in picture pixels.
    pub height: u16,
    /// Red, green, blue and alpha of each pixel, row by row from the top.
    pub rgba: Vec<u8>,
}

/// The device pixel at which picture pixel `i` begins, `cells` picture pixels making a cell of
/// `per` device pixels: rounded up, so that a device pixel is its picture pixel's.
fn edge(i: u32, per: u32, cells: u32) -> u32 {
    i.saturating_mul(per).div_ceil(cells)
}

impl Picture {
    /// The width and height in device pixels for cells of `cell` device pixels. Where a
    /// picture pixel is no whole number of them, some are a device pixel wider than others.
    pub fn device(&self, cell: (u16, u16)) -> (u32, u32) {
        (
            edge(u32::from(self.width), u32::from(cell.0), 2),
            edge(u32::from(self.height), u32::from(cell.1), 4),
        )
    }

    /// Gives `each` the rows of device pixels for cells of `cell` device pixels, from the top:
    /// the red, green, blue and alpha of one row, and how many rows in a row are the same.
    pub fn rows(&self, cell: (u16, u16), each: &mut dyn FnMut(&[u8], u32)) {
        let (cw, ch) = (u32::from(cell.0), u32::from(cell.1));
        let wide = usize::from(self.width).max(1) * 4;
        let mut line = Vec::new();
        for (y, row) in (0..u32::from(self.height)).zip(self.rgba.chunks_exact(wide)) {
            line.clear();
            for (x, pixel) in (0..).zip(row.as_chunks::<4>().0.iter()) {
                for _ in edge(x, cw, 2)..edge(x + 1, cw, 2) {
                    line.extend_from_slice(pixel);
                }
            }
            each(&line, edge(y + 1, ch, 4) - edge(y, ch, 4));
        }
    }
}
