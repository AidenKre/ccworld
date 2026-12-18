//! A picture that a canvas is made from again and again, kept as runs of one colour that can
//! be read from the middle of a row: a frame takes back only the blocks it wrote, and as runs
//! the picture takes a fraction of the memory it has as pixels.
//!
//! Must not know: what the picture shows, sessions, files, cells.

use ccworld_term::Rgb;

use super::Canvas;
use super::fill::fill_doubling;
use super::packed::{BLOCK, Run, run_ends};
use super::track::{BLOCK_H, BLOCK_SIZE, BLOCK_W, fresh, mark};

#[cfg(test)]
mod differing_tests;
#[cfg(test)]
mod tests;

/// The pixels of a row that one entry of the index finds. A multiple of a block's width, so
/// that a block's first pixel is found by one entry, and few enough for one bit each of a
/// `u64` and for the length of a run.
const SEGMENT: usize = 64;
// A segment's ends are found by one call of `run_ends`, which finds those of `BLOCK` pixels.
const _: () = assert!(SEGMENT <= BLOCK);

/// The pixels of a [`Canvas`] as runs, from which a canvas of the same size is made again,
/// whole or only where it was written ([`Canvas::restore_from`]).
#[derive(Debug, Default)]
pub struct Backing {
    /// Width of the canvas held, in pixels.
    w: i32,
    /// Height of the canvas held, in pixels.
    h: i32,
    /// Names this packing, as `fresh` does a state of a canvas; 0 before the first.
    name: u64,
    /// For each [`SEGMENT`] of each row of pixels, where its runs start in `runs`.
    starts: Vec<u32>,
    /// Every run, row by row, left to right; none goes past the end of its segment.
    runs: Vec<Run>,
}

/// `v` as an index no larger than `most`; a negative one is 0.
fn within(v: i32, most: usize) -> usize {
    usize::try_from(v).unwrap_or(0).min(most)
}

impl Backing {
    /// Holds the pixels of `canvas`, replacing what was held; the room is kept.
    fn pack(&mut self, canvas: &Canvas) {
        (self.w, self.h) = (canvas.w, canvas.h);
        self.name = fresh();
        self.starts.clear();
        self.runs.clear();
        let width = usize::try_from(canvas.w).unwrap_or(0);
        for row in canvas.px.chunks_exact(width.max(1)) {
            for segment in row.chunks(SEGMENT) {
                let first = u32::try_from(self.runs.len()).unwrap_or(u32::MAX);
                self.starts.push(first);
                // Bit `k` is set where a run ends after pixel `k`, found for the whole
                // segment without a branch, as `Packed` does.
                let mut ends = run_ends(segment, segment.get(1..).unwrap_or_default())
                    | 1u64 << (segment.len() - 1);
                let mut start = 0;
                while ends != 0 {
                    let end = ends.trailing_zeros() as usize + 1;
                    ends &= ends - 1;
                    self.runs.push(Run {
                        len: u8::try_from(end - start).unwrap_or(u8::MAX),
                        colour: segment[start],
                    });
                    start = end;
                }
            }
        }
    }

    /// How many bytes the runs and their index take.
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        size_of_val(self.starts.as_slice()) + size_of_val(self.runs.as_slice())
    }

    /// Sets, in `blocks`, the bit of every block of `canvas` whose pixels are not those held,
    /// numbered as a tracker numbers them; `false`, with nothing set, when the sizes differ.
    fn mark_differing(&self, canvas: &Canvas, blocks: &mut [u64]) -> bool {
        if (self.w, self.h) != (canvas.w, canvas.h) {
            return false;
        }
        let w = usize::try_from(self.w).unwrap_or(0);
        let across = w.div_ceil(BLOCK_W);
        // The runs of one row end with it and the next row's follow, so they are read in order.
        let mut runs = self.runs.iter();
        for (y, row) in canvas.px.chunks_exact(w.max(1)).enumerate() {
            let first = y / BLOCK_H * across;
            let mut x = 0;
            for run in runs.by_ref() {
                let end = x + usize::from(run.len);
                while x < end {
                    // The pixels of one block that the run covers, read against its colour
                    // alone: what differs in any channel is found by one fold, without a
                    // branch, and the block is marked once for the stretch.
                    let stop = (x / BLOCK_W * BLOCK_W + BLOCK_W).min(end);
                    let seen = row.get(x..stop).unwrap_or_default().iter();
                    let diff = seen.fold(0u8, |acc, p| {
                        acc | (p.r ^ run.colour.r) | (p.g ^ run.colour.g) | (p.b ^ run.colour.b)
                    });
                    if diff != 0 {
                        mark(blocks, first + x / BLOCK_W);
                    }
                    x = stop;
                }
                if x >= w {
                    break;
                }
            }
        }
        true
    }

    /// Writes the pixels `x0..x1` of row `y` into `row`, that row of a canvas, whole.
    fn fill(&self, row: &mut [Rgb], y: usize, x0: usize, x1: usize) {
        let first = x0 / SEGMENT;
        let entry = y * row.len().div_ceil(SEGMENT) + first;
        let Some(&start) = self.starts.get(entry) else {
            return;
        };
        let runs = self.runs.get(start as usize..).unwrap_or_default();
        let mut at = first * SEGMENT;
        for run in runs {
            let end = at + usize::from(run.len);
            // The runs before `x0` give no span.
            if let Some(span) = row.get_mut(at.max(x0)..end.min(x1)) {
                // Below this a run is too short to repay the copies.
                if span.len() >= 16 {
                    fill_doubling(span, run.colour);
                } else {
                    span.fill(run.colour);
                }
            }
            if end >= x1 {
                break;
            }
            at = end;
        }
    }

    /// Writes the pixels `x0..x1` of the rows of one block, from row `y` down, into `px`, the
    /// pixels of a canvas of this size; what lies past the canvas is left out.
    fn put(&self, px: &mut [Rgb], (x0, x1, y): (i32, i32, i32)) {
        let w = usize::try_from(self.w).unwrap_or(0);
        let h = usize::try_from(self.h).unwrap_or(0);
        let (x0, x1) = (within(x0, w), within(x1, w));
        for y in within(y, h)..within(y + BLOCK_SIZE.1, h) {
            if let Some(row) = px.get_mut(y * w..(y + 1) * w) {
                self.fill(row, y, x0, x1);
            }
        }
    }
}

impl Canvas {
    /// Holds the pixels in `backing`, replacing what it held, and counts this canvas as made
    /// from it: the next [`Canvas::restore_from`] of a canvas that tracks puts back only the
    /// blocks written from now on. For a reader every block counts as changed, as after a
    /// copy.
    pub fn keep_in(&mut self, backing: &mut Backing) {
        backing.pack(self);
        if let Some(track) = self.track.as_mut() {
            track.copied(backing.name);
        }
    }

    /// Lets `paint` replace the pixels of the canvas, then holds them in `backing` as
    /// [`Canvas::keep_in`] does, with this difference for a reader: a canvas that was made from
    /// `backing` and tracks is changed only in the blocks that were written since, the blocks
    /// already changed, and the blocks whose pixels are not those `backing` held. Any other
    /// canvas is changed everywhere.
    pub fn rebase(&mut self, backing: &mut Backing, paint: impl FnOnce(&mut Canvas)) {
        // Untracked while `paint` writes: its writes are no change for a reader, which is told
        // only of the blocks found to differ.
        let track = self.track.take();
        let written = track.as_ref().and_then(|t| t.written_since(backing.name));
        paint(self);
        self.track = track;
        if let Some(mut blocks) = written
            && backing.mark_differing(self, &mut blocks)
        {
            backing.pack(self);
            if let Some(track) = self.track.as_mut() {
                track.rebased(backing.name, &blocks);
            }
        } else {
            self.keep_in(backing);
        }
    }

    /// [`Canvas::copy_from`] of the canvas that `backing` holds: the same pixels and the same
    /// changes, and `false`, with no change, when the sizes differ.
    pub fn restore_from(&mut self, backing: &Backing) -> bool {
        if (self.w, self.h) != (backing.w, backing.h) {
            return false;
        }
        match self.track.take() {
            Some(mut track) if track.matches(backing.name) => {
                // The blocks come row by row, left to right: neighbours are written as one
                // stretch, which is found in the runs once.
                let (mut x0, mut x1, mut y) = (0, 0, 0);
                track.restore(|x, top| {
                    if top != y || x != x1 {
                        backing.put(&mut self.px, (x0, x1, y));
                        (x0, y) = (x, top);
                    }
                    x1 = x + BLOCK_SIZE.0;
                });
                backing.put(&mut self.px, (x0, x1, y));
                self.track = Some(track);
            }
            mut track => {
                for top in (0..self.h).step_by(usize::try_from(BLOCK_SIZE.1).unwrap_or(1)) {
                    backing.put(&mut self.px, (0, self.w, top));
                }
                if let Some(track) = track.as_mut() {
                    track.copied(backing.name);
                }
                self.track = track;
            }
        }
        self.stamp = fresh();
        true
    }
}
