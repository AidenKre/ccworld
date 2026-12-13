//! A layer of opaque pixels over a picture, kept as runs of one colour: a layer that covers
//! little of the picture (the island, the harbour) or in long stretches (the sea ice) takes
//! memory in proportion to what it covers, not to the picture's size.
//!
//! Must not know: what a layer shows, sessions, files, cells.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

/// A stretch of one colour in one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    /// The first column.
    x: u32,
    /// How many columns.
    len: u32,
    /// The colour.
    colour: Rgb,
}

/// The pixels a layer covers, row by row, as runs; every other pixel shows what is under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layer {
    /// For each row, where its runs start in `runs`, and one more entry for the end of the
    /// last row; empty for a layer that covers nothing.
    starts: Vec<u32>,
    /// Every run, row by row, left to right.
    runs: Vec<Run>,
}

impl Layer {
    /// The layer of a picture `width` pixels wide whose pixels, row-major, are `pixels`: `None`
    /// leaves a pixel to what is under it. A partial last row counts as a whole one; a layer
    /// that covers nothing, or a `width` of 0, is empty.
    pub fn from_pixels(pixels: impl IntoIterator<Item = Option<Rgb>>, width: i32) -> Layer {
        let w = u32::try_from(width).unwrap_or(0);
        let mut layer = Layer::default();
        if w == 0 {
            return layer;
        }
        let (mut col, mut joined) = (0u32, false);
        layer.starts.push(0);
        for p in pixels {
            match (p, layer.runs.last_mut()) {
                (Some(c), Some(run)) if joined && run.colour == c => run.len += 1,
                (Some(colour), _) => {
                    layer.runs.push(Run {
                        x: col,
                        len: 1,
                        colour,
                    });
                    joined = true;
                }
                (None, _) => joined = false,
            }
            col += 1;
            if col == w {
                (col, joined) = (0, false);
                layer.starts.push(layer.next());
            }
        }
        if col != 0 {
            layer.starts.push(layer.next());
        }
        if layer.runs.is_empty() {
            return Layer::default();
        }
        layer
    }

    /// Where the next run will start in `runs`.
    fn next(&self) -> u32 {
        u32::try_from(self.runs.len()).unwrap_or(u32::MAX)
    }

    /// Whether the layer covers nothing.
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// Every run as (row, first column, columns, colour), row by row, left to right.
    pub fn runs(&self) -> impl Iterator<Item = (i32, i32, i32, Rgb)> + '_ {
        let rows = self.starts.windows(2).enumerate();
        rows.flat_map(move |(y, pair)| {
            let at = |i: Option<&u32>| usize::try_from(i.copied().unwrap_or(0)).unwrap_or(0);
            let row = self.runs.get(at(pair.first())..at(pair.get(1)));
            let y = i32::try_from(y).unwrap_or(i32::MAX);
            row.into_iter().flatten().map(move |r| {
                let x = i32::try_from(r.x).unwrap_or(i32::MAX);
                (y, x, i32::try_from(r.len).unwrap_or(i32::MAX), r.colour)
            })
        })
    }
}
