//! The pixel canvas the art is drawn on, with a checksum to pin finished art and a PNG
//! writer so a person can look at it.
//!
//! Integers only (ADR 0003): alpha is a `u16` in 0..=256, fractions are `Fx`. Every write
//! outside the canvas is ignored.
//!
//! Must not know: sessions, files, cells.

mod backing;
#[cfg(test)]
mod cell_tests;
mod packed;
mod png;
#[cfg(test)]
mod tests;
mod track;
#[cfg(test)]
mod track_tests;

pub use track::{BLOCK_CELLS, Changes, Seen};
use track::{BLOCK_SIZE, Track, fresh};
mod under;

pub use backing::Backing;
pub use packed::Packed;
pub use under::{CellPixels, Over, Under};

use ccworld_term::Rgb;

use super::fixed::{
    Fx, HALF, ONE, ceil, clamp_u8, div, floor, fx, hypot, line_points, mul, polygon_spans, round,
};
use super::layer::Layer;

/// Opacity from 0 (none) to 256 (full); larger values count as 256.
pub type Alpha = u16;

/// The full opacity.
const FULL: i64 = 256;

/// `a` toward `b` by `t`/256 per channel, rounded half up; `t` above 256 counts as 256.
pub fn mix(a: Rgb, b: Rgb, t: Alpha) -> Rgb {
    let t = i64::from(t).min(FULL);
    let ch = |a: u8, b: u8| {
        let v = (i64::from(a) * (FULL - t) + i64::from(b) * t + 128) >> 8;
        clamp_u8(i32::try_from(v).unwrap_or(0))
    };
    Rgb::new(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b))
}

/// `c` scaled by `f` (`ONE` is unchanged) per channel, rounded and clamped to 0..=255.
pub fn shade(c: Rgb, f: Fx) -> Rgb {
    let ch = |v: u8| clamp_u8(round(mul(fx(i32::from(v)), f)));
    Rgb::new(ch(c.r), ch(c.g), ch(c.b))
}

/// A picture whose pixels can be read and drawn on.
pub trait Surface {
    /// The pixel at `(x, y)`, `None` outside.
    fn get(&self, x: i32, y: i32) -> Option<Rgb>;
    /// Replaces the pixel at `(x, y)`; outside is ignored.
    fn set(&mut self, x: i32, y: i32, c: Rgb);
    /// Mixes `c` into the pixel at `(x, y)` by `a`.
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: Alpha);
}

impl Surface for Canvas {
    fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        Canvas::get(self, x, y)
    }

    fn set(&mut self, x: i32, y: i32, c: Rgb) {
        Canvas::set(self, x, y, c);
    }

    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: Alpha) {
        Canvas::blend(self, x, y, c, a);
    }
}

/// A grid of opaque pixels, black at first.
#[derive(Debug, Default)]
pub struct Canvas {
    /// Width in pixels.
    w: i32,
    /// Height in pixels.
    h: i32,
    /// Row-major pixels, `w * h` of them.
    px: Vec<Rgb>,
    /// Names the state of the pixels after the last whole copy or run of writes, so that a
    /// canvas copied from this one can tell whether it holds this state; 0 after a write of
    /// a single pixel, which names nothing.
    stamp: u64,
    /// The blocks written, for a canvas that is [`Canvas::track`]ed.
    track: Option<Box<Track>>,
}

impl Clone for Canvas {
    /// A copy of the pixels, which does not track what is written to it.
    fn clone(&self) -> Canvas {
        Canvas {
            w: self.w,
            h: self.h,
            px: self.px.clone(),
            stamp: self.state_name(),
            track: None,
        }
    }
}

impl PartialEq for Canvas {
    fn eq(&self, other: &Canvas) -> bool {
        (self.w, self.h, &self.px) == (other.w, other.h, &other.px)
    }
}

impl Eq for Canvas {}

impl Canvas {
    /// A black canvas; a negative size counts as 0.
    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.max(0), h.max(0));
        let n = usize::try_from(i64::from(w) * i64::from(h)).unwrap_or(0);
        Canvas {
            w,
            h,
            px: vec![Rgb::default(); n],
            stamp: 0,
            track: None,
        }
    }

    /// Starts to note which blocks of 4 x 1 cells are written, so that [`Canvas::copy_from`]
    /// a canvas it was last copied from again puts back only those, and so that a reader can
    /// ask for [`Canvas::changes`]. Every block counts as changed until the first copy.
    pub fn track(&mut self) {
        self.track = Some(Box::new(Track::new(self.w, self.h)));
    }

    /// The blocks that may differ from the canvas as the reader, which was told `seen` when it
    /// last took the changes, holds it; `None` when it holds nothing of this canvas, or the
    /// canvas does not [`Canvas::track`].
    pub fn changes(&self, seen: Option<Seen>) -> Option<Changes<'_>> {
        self.track.as_ref()?.changes(seen)
    }

    /// Counts the changes as taken by one reader, who is to pass what this returns to the
    /// next [`Canvas::changes`]; `None` when the canvas does not track.
    pub fn take_changes(&mut self) -> Option<Seen> {
        self.track.as_mut().map(|t| t.take())
    }

    /// Lets `paint` write what it likes on the canvas as a scratch, for a picture that is read
    /// from it and then written over: the writes are put back by the next [`Canvas::copy_from`]
    /// of the base the canvas was copied from, but are not changes for a reader, who holds the
    /// blocks as they are put back. Only for a canvas that is made equal to that base again
    /// before it is read.
    pub fn scratch(&mut self, paint: impl FnOnce(&mut Canvas)) {
        let track = self.track.take();
        paint(self);
        self.track = track;
        if let Some(track) = self.track.as_mut() {
            track.scratched();
        }
    }

    /// Notes that the pixels `x0..x1` of row `y`, which are on the canvas, were written.
    fn wrote_span(&mut self, y: i32, x0: i32, x1: i32) {
        if let Some(track) = self.track.as_mut() {
            track.touch_span(y, x0, x1);
        }
    }

    /// Names the state after a run of writes that [`Canvas::wrote_span`] noted, when nobody
    /// tracks the writes.
    fn named(&mut self) {
        if self.track.is_none() {
            self.stamp = fresh();
        }
    }

    /// The name of the state of the pixels for a canvas that copies from this one: 0, which
    /// names nothing, when this canvas tracks, since its writes do not renew `stamp`.
    fn state_name(&self) -> u64 {
        if self.track.is_some() { 0 } else { self.stamp }
    }

    /// Width in pixels.
    pub fn width(&self) -> i32 {
        self.w
    }

    /// Height in pixels.
    pub fn height(&self) -> i32 {
        self.h
    }

    /// The index of `(x, y)` in `px`, `None` outside the canvas.
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        usize::try_from(i64::from(y) * i64::from(self.w) + i64::from(x)).ok()
    }

    /// The pixel at `(x, y)` for writing, `None` outside the canvas.
    fn at(&mut self, x: i32, y: i32) -> Option<&mut Rgb> {
        let i = self.index(x, y)?;
        match self.track.as_mut() {
            Some(track) => track.touch(x, y),
            None => self.stamp = 0,
        }
        self.px.get_mut(i)
    }

    /// The pixel at `(x, y)`, `None` outside.
    pub fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        self.px.get(self.index(x, y)?).copied()
    }

    /// Replaces the pixel at `(x, y)`; outside is ignored.
    pub fn set(&mut self, x: i32, y: i32, c: Rgb) {
        if let Some(p) = self.at(x, y) {
            *p = c;
        }
    }

    /// Every pixel, row-major.
    pub fn pixels(&self) -> &[Rgb] {
        &self.px
    }

    /// FNV-1a 64 over the red, green and blue of each pixel, row-major: the one checksum
    /// every art test pins.
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for p in &self.px {
            for b in [p.r, p.g, p.b] {
                h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        h
    }

    /// Copies every pixel of `other`; `false`, with no change, when the sizes differ. A canvas
    /// that tracks and was last copied from `other`, which has not changed since, puts back
    /// only the blocks written since, and the result is the same.
    pub fn copy_from(&mut self, other: &Canvas) -> bool {
        if self.w != other.w || self.h != other.h {
            return false;
        }
        let put_back = self
            .track
            .as_ref()
            .map(|track| track.matches(other.state_name()));
        if put_back == Some(true) {
            // Out of `self` while its blocks are copied, as `copy_block` would note them.
            if let Some(mut track) = self.track.take() {
                track.restore(|x, y| self.copy_block(other, (x, y), BLOCK_SIZE));
                self.track = Some(track);
            }
        } else {
            self.px.clone_from(&other.px);
            if let Some(track) = self.track.as_mut() {
                track.copied(other.state_name());
            }
        }
        self.stamp = fresh();
        true
    }

    /// Copies the `w` x `h` block at `(x, y)` of `other` into the same place here, clipped to
    /// both canvases.
    pub fn copy_block(&mut self, other: &Canvas, at: (i32, i32), size: (i32, i32)) {
        let (x0, x1) = (at.0.max(0), (at.0 + size.0).min(self.w).min(other.w));
        for y in at.1.max(0)..(at.1 + size.1).min(self.h).min(other.h) {
            if let (Some(from), Some(to)) = (other.index(x0, y), self.index(x0, y))
                && x1 > x0
            {
                let n = usize::try_from(x1 - x0).unwrap_or(0);
                self.px[to..to + n].copy_from_slice(&other.px[from..from + n]);
                self.wrote_span(y, x0, x1);
            }
        }
        self.named();
    }

    /// Copies the 2 x 4 pixels of cell (`col`, `row`) of `other` into the same place here;
    /// nothing when the cell is not whole in both. A block of fixed size, so that a snow
    /// frame's thousand cells are moved without a call to `memmove` for each row.
    pub fn copy_cell(&mut self, other: &Canvas, col: usize, row: usize) {
        let width = usize::try_from(self.w).unwrap_or(0);
        if self.w != other.w || self.h != other.h || col * 2 + 2 > width {
            return;
        }
        for line in 0..4 {
            let at = (row * 4 + line) * width + col * 2;
            if let (Some(to), Some(from)) = (self.px.get_mut(at..at + 2), other.px.get(at..at + 2))
                && let (Ok(to), Ok(from)) =
                    (<&mut [Rgb; 2]>::try_from(to), <&[Rgb; 2]>::try_from(from))
            {
                *to = *from;
                let y = i32::try_from(row * 4 + line).unwrap_or(0);
                let x = i32::try_from(col * 2).unwrap_or(0);
                self.wrote_span(y, x, x + 2);
            }
        }
        self.named();
    }

    /// The 2 x 4 pixels of cell (`col`, `row`), a row of two after another; `None` unless the
    /// cell is whole in the canvas.
    pub fn cell(&self, col: usize, row: usize) -> Option<[Rgb; 8]> {
        let width = usize::try_from(self.w).unwrap_or(0);
        let at = row * 4 * width + col * 2;
        let mut out = [Rgb::default(); 8];
        if col * 2 + 2 > width {
            return None;
        }
        for (line, to) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let from = at + line * width;
            let pair = <&[Rgb; 2]>::try_from(self.px.get(from..from + 2)?).ok()?;
            *to = *pair;
        }
        Some(out)
    }

    /// Mixes `c` into the pixel at `(x, y)` by `a`.
    pub fn blend(&mut self, x: i32, y: i32, c: Rgb, a: Alpha) {
        if let Some(p) = self.at(x, y) {
            *p = mix(*p, c, a);
        }
    }

    /// Adds `c` scaled by `a`/256 to the pixel at `(x, y)`, clamped at 255 (light).
    pub fn add(&mut self, x: i32, y: i32, c: Rgb, a: Alpha) {
        let a = i32::from(a.min(256));
        let ch = |o: u8, v: u8| clamp_u8(i32::from(o) + ((i32::from(v) * a + 128) >> 8));
        if let Some(p) = self.at(x, y) {
            *p = Rgb::new(ch(p.r, c.r), ch(p.g, c.g), ch(p.b, c.b));
        }
    }

    /// Blends the pixels `x0..=x1` of row `y`, clipped to the canvas.
    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, c: Rgb, a: Alpha) {
        for x in x0.max(0)..=x1.min(self.w - 1) {
            self.blend(x, y, c, a);
        }
    }

    /// Blends the Bresenham line from `p0` to `p1`, both ends included.
    pub fn line(&mut self, p0: (i32, i32), p1: (i32, i32), c: Rgb, a: Alpha) {
        line_points(p0, p1, &mut |x, y| self.blend(x, y, c, a));
    }

    /// Blends every pixel of the rectangle with corners `p0` and `p1`, ends included.
    pub fn rect(&mut self, p0: (i32, i32), p1: (i32, i32), c: Rgb, a: Alpha) {
        for y in p0.1.max(0)..=p1.1.min(self.h - 1) {
            self.hline(p0.0, p1.0, y, c, a);
        }
    }

    /// Blends every pixel whose distance from `centre` is at most `r`. The centre is a pixel
    /// index; `polygon` works on pixel centres, so add `HALF` to align a disc with one.
    pub fn disc(&mut self, centre: (Fx, Fx), r: Fx, c: Rgb, a: Alpha) {
        let x0 = floor(centre.0.saturating_sub(r)).max(0);
        let x1 = ceil(centre.0.saturating_add(r)).min(self.w - 1);
        let y0 = floor(centre.1.saturating_sub(r)).max(0);
        let y1 = ceil(centre.1.saturating_add(r)).min(self.h - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if hypot(fx(x) - centre.0, fx(y) - centre.1) <= r {
                    self.blend(x, y, c, a);
                }
            }
        }
    }

    /// Adds light that fades from `a` at `at` to nothing past `radius` pixels. Only the
    /// pixels on the canvas are visited, so a huge radius costs no more than the canvas.
    pub fn glow(&mut self, at: (i32, i32), c: Rgb, radius: i32, a: Alpha) {
        let reach = fx(radius.max(0)).saturating_add(HALF);
        let span = |at: i32, size: i32| {
            let lo = (-i64::from(radius)).max(-i64::from(at));
            let hi = i64::from(radius).min(i64::from(size) - 1 - i64::from(at));
            lo..=hi
        };
        for dy in span(at.1, self.h) {
            for dx in span(at.0, self.w) {
                let (dx, dy) = (
                    i32::try_from(dx).unwrap_or(0),
                    i32::try_from(dy).unwrap_or(0),
                );
                let dist = hypot(fx(dx), fx(dy));
                if dist > fx(radius) {
                    continue;
                }
                let falloff = ONE - div(dist, reach);
                let strength = round(mul(fx(i32::from(a)), mul(falloff, falloff)));
                let strength = Alpha::try_from(strength).unwrap_or(0);
                self.add(at.0 + dx, at.1 + dy, c, strength);
            }
        }
    }

    /// Fills rows `y0..y1` with a vertical gradient through `stops` (position 0..=256 down
    /// the rows, colour): the first row is the first stop, the last row the last.
    pub fn vgrad(&mut self, y0: i32, y1: i32, stops: &[(Alpha, Rgb)]) {
        let span = (i64::from(y1) - i64::from(y0) - 1).max(1);
        for y in y0.max(0)..y1.min(self.h) {
            let t = ((i64::from(y) - i64::from(y0)) * FULL / span).clamp(0, FULL);
            let Some(c) = gradient_colour(stops, t) else {
                return;
            };
            for x in 0..self.w {
                self.set(x, y, c);
            }
        }
    }

    /// Fills the polygon with corners `pts`, each pixel blended once.
    pub fn polygon(&mut self, pts: &[(Fx, Fx)], c: Rgb, a: Alpha) {
        polygon_spans(pts, &mut |y, x0, x1| self.hline(x0, x1, y, c, a));
    }

    /// Writes the `Some` pixels of a `width`-wide picture with its top left at `at`.
    pub fn paste(&mut self, pixels: &[Option<Rgb>], width: i32, at: (i32, i32)) {
        let w = usize::try_from(width).unwrap_or(0);
        if w == 0 {
            return;
        }
        for (i, p) in pixels.iter().enumerate() {
            if let (Some(c), Ok(col), Ok(row)) = (p, i32::try_from(i % w), i32::try_from(i / w)) {
                self.set(at.0.saturating_add(col), at.1.saturating_add(row), *c);
            }
        }
    }

    /// Writes every pixel `layer` covers, with its top left at `at`; what falls outside is
    /// ignored. The result is that of [`Canvas::paste`] of the same pixels, run by run.
    pub fn lay(&mut self, layer: &Layer, at: (i32, i32)) {
        for (row, col, len, colour) in layer.runs() {
            let (x, y) = (at.0.saturating_add(col), at.1.saturating_add(row));
            let first = x.max(0);
            let last = x.saturating_add(len).min(self.w);
            if let (Some(i), Ok(n)) = (self.index(first, y), usize::try_from(last - first))
                && let Some(run) = self.px.get_mut(i..i + n)
            {
                run.fill(colour);
                self.wrote_span(y, first, last);
            }
        }
        self.named();
    }

    /// The canvas as the bytes of an 8-bit RGB PNG (stored deflate); writes no file.
    pub fn to_png(&self) -> Vec<u8> {
        let rgb: Vec<u8> = self.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        let (w, h) = (
            u32::try_from(self.w).unwrap_or(0),
            u32::try_from(self.h).unwrap_or(0),
        );
        png::encode(w, h, &rgb)
    }
}

/// The colour of `stops` at position `t` (0..=256): the first colour before the first stop,
/// the last after the last, mixed between neighbours; `None` without stops.
fn gradient_colour(stops: &[(Alpha, Rgb)], t: i64) -> Option<Rgb> {
    let (first, last) = (stops.first()?, stops.last()?);
    if t <= i64::from(first.0) {
        return Some(first.1);
    }
    for pair in stops.windows(2) {
        let (&(t0, c0), &(t1, c1)) = (pair.first()?, pair.get(1)?);
        if t <= i64::from(t1) {
            let local = (t - i64::from(t0)) * FULL / i64::from(t1.saturating_sub(t0)).max(1);
            return Some(mix(
                c0,
                c1,
                Alpha::try_from(local.clamp(0, FULL)).unwrap_or(0),
            ));
        }
    }
    Some(last.1)
}
