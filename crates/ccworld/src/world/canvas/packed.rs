//! A canvas kept as runs of one colour, for a picture that is held for seconds and read only
//! now and then: the sky and sea take 4 bytes a run, and a run is 8 pixels on average at
//! 408 x 120 cells against 3 bytes a pixel.
//!
//! Must not know: what the picture shows, sessions, files, cells.

use ccworld_term::Rgb;

use super::Canvas;

#[cfg(test)]
pub(super) mod ends_tests;
#[cfg(test)]
mod tests;

/// The most pixels in one run: a longer stretch is cut into runs of this many.
const LONGEST: usize = u8::MAX as usize;
/// The pixels whose ends are found at once.
pub(super) const BLOCK: usize = 64;

/// Tells `canvas` that every pixel of the rows from `row` down was written, as its own
/// writers do: a canvas that tracks puts those blocks back and shows them to its readers, and
/// one that does not renews the name of its state.
fn wrote_rows(canvas: &mut Canvas, row: i32) {
    for y in row.max(0)..canvas.h {
        canvas.wrote_span(y, 0, canvas.w);
    }
    canvas.named();
}

/// A stretch of one colour, going on from the one before it; in a [`Packed`] across the end
/// of a row if need be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Run {
    /// How many pixels, 1 to `LONGEST`.
    pub(super) len: u8,
    /// The colour.
    pub(super) colour: Rgb,
}

/// Whether two pixels differ, found without a branch.
fn differs(a: Rgb, b: Rgb) -> bool {
    (a.r ^ b.r) | (a.g ^ b.g) | (a.b ^ b.b) != 0
}

/// A bit for each of up to [`BLOCK`] pixels of `chunk`: set where the pixel differs from the
/// one at the same place in `next`, which is `chunk` moved on by one pixel; the bits of the
/// pixels that `next` has none to compare with are clear.
///
/// The differences are first made one byte each, which the compiler does for many pixels at
/// once, and then eight bytes at a time gathered into a byte of bits: a pack of a sea of
/// 1360 x 800 took 1.0 ms against 3.0 ms with each bit set on its own.
pub(super) fn run_ends(chunk: &[Rgb], next: &[Rgb]) -> u64 {
    let mut flags = [0u8; BLOCK];
    for ((flag, a), b) in flags.iter_mut().zip(chunk).zip(next) {
        *flag = u8::from(differs(*a, *b));
    }
    let (words, _) = flags.as_chunks::<8>();
    let mut bits = 0u64;
    for (i, word) in words.iter().enumerate() {
        // Each byte is 0 or 1; the product puts byte `j` as bit `56 + j`, with no carry.
        let gathered = u64::from_le_bytes(*word).wrapping_mul(0x0102_0408_1020_4080) >> 56;
        bits |= gathered << (8 * i);
    }
    bits
}

/// The pixels of a [`Canvas`] as runs, to be written back into a canvas of the same size.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Packed {
    /// Width of the canvas packed, in pixels.
    w: i32,
    /// Height of the canvas packed, in pixels.
    h: i32,
    /// Every run, in order; the room is kept between packs.
    runs: Vec<Run>,
}

impl Packed {
    /// Holds the pixels of `canvas`, replacing what was held. The room of the last pack is
    /// kept, so packing a picture of the same kind again allocates nothing.
    pub fn pack(&mut self, canvas: &Canvas) {
        (self.w, self.h) = (canvas.w, canvas.h);
        self.runs.clear();
        let px = &canvas.px;
        let mut start = 0;
        for (block, chunk) in px.chunks(BLOCK).enumerate() {
            let base = block * BLOCK;
            // Bit `k` is set where the pixel `base + k` differs from the next one, which is
            // found for 64 pixels without a branch, and then only the set bits are walked.
            let mut ends = run_ends(chunk, px.get(base + 1..).unwrap_or_default());
            while ends != 0 {
                let end = base + usize::try_from(ends.trailing_zeros()).unwrap_or(0) + 1;
                ends &= ends - 1;
                self.push(px.get(start), end - start);
                start = end;
            }
        }
        self.push(px.get(start), px.len() - start);
    }

    /// Adds `len` pixels of `colour`, as several runs if there are more than `LONGEST`.
    fn push(&mut self, colour: Option<&Rgb>, len: usize) {
        let Some(&colour) = colour else {
            return;
        };
        let mut left = len;
        while left > 0 {
            let part = left.min(LONGEST);
            self.runs.push(Run {
                len: u8::try_from(part).unwrap_or(u8::MAX),
                colour,
            });
            left -= part;
        }
    }

    /// Writes the pixels held into `canvas`, every one of them; `false`, with no change, when
    /// the canvas is not the size of the one packed.
    pub fn unpack_into(&self, canvas: &mut Canvas) -> bool {
        if (self.w, self.h) != (canvas.w, canvas.h) {
            return false;
        }
        let mut rest = canvas.px.as_mut_slice();
        for run in &self.runs {
            let len = usize::from(run.len).min(rest.len());
            // Four pixels are written whatever the length, the next run writing over the
            // excess: most runs are that short, and a branch on each length costs more than
            // the pixels do.
            if let Some(head) = rest.first_chunk_mut::<4>() {
                *head = [run.colour; 4];
                if let Some(more) = rest.get_mut(4..len) {
                    more.fill(run.colour);
                }
            } else if let Some(span) = rest.get_mut(..len) {
                span.fill(run.colour);
            }
            rest = rest.split_at_mut(len).1;
        }
        wrote_rows(canvas, 0);
        true
    }

    /// Writes the pixels held in the rows from `row` down into `canvas`, and nothing above;
    /// `false`, with no change, when the canvas is not the size of the one packed.
    pub fn unpack_rows_from(&self, canvas: &mut Canvas, row: i32) -> bool {
        if (self.w, self.h) != (canvas.w, canvas.h) {
            return false;
        }
        let first = usize::try_from(i64::from(row.max(0)) * i64::from(self.w)).unwrap_or(0);
        let mut end = canvas.px.len();
        for run in self.runs.iter().rev() {
            if end <= first {
                break;
            }
            let start = end.saturating_sub(usize::from(run.len));
            if let Some(span) = canvas.px.get_mut(start.max(first)..end) {
                span.fill(run.colour);
            }
            end = start;
        }
        wrote_rows(canvas, row);
        true
    }

    /// The pixels held, as a canvas of their own.
    pub fn to_canvas(&self) -> Canvas {
        let mut canvas = Canvas::new(self.w, self.h);
        self.unpack_into(&mut canvas);
        canvas
    }

    /// How many runs are held.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.runs.len()
    }
}
