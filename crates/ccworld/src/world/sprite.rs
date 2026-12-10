//! Sprites: small pixel images placed on the canvas.
//!
//! Must not know: sessions, files, cells.

use super::fixed::{Fx, HALF, polygon_spans, round};
use ccworld_term::Rgb;

/// A transparent-by-default pixel image; `None` pixels are not painted when pasted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    w: i32,
    h: i32,
    px: Vec<Option<Rgb>>,
}

impl Sprite {
    /// A fully transparent sprite; a negative size counts as 0.
    pub fn new(w: i32, h: i32) -> Sprite {
        let (w, h) = (w.max(0), h.max(0));
        let len = usize::try_from(i64::from(w) * i64::from(h)).unwrap_or(0);
        Sprite {
            w,
            h,
            px: vec![None; len],
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> i32 {
        self.w
    }

    /// Height in pixels.
    pub fn height(&self) -> i32 {
        self.h
    }

    /// Position of `(x, y)` in `px`, or `None` outside the sprite.
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        usize::try_from(i64::from(y) * i64::from(self.w) + i64::from(x)).ok()
    }

    /// The colour at `(x, y)`; `None` outside the sprite or where transparent.
    pub fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        self.index(x, y).and_then(|i| self.px[i])
    }

    /// Paints one pixel; writes outside the sprite are ignored.
    pub fn put(&mut self, x: i32, y: i32, c: Rgb) {
        if let Some(i) = self.index(x, y) {
            self.px[i] = Some(c);
        }
    }

    /// All pixels, row-major, `width() * height()` of them.
    pub fn pixels(&self) -> &[Option<Rgb>] {
        &self.px
    }

    /// The smallest box holding every painted pixel, as inclusive (left, top, right, bottom);
    /// `None` when nothing is painted.
    pub fn bounds(&self) -> Option<(i32, i32, i32, i32)> {
        self.bounds_in((0, self.w - 1))
    }

    /// The smallest box holding every painted pixel in the columns `columns.0` to `columns.1`,
    /// both included, as (left, top, right, bottom); `None` when none of them is painted.
    pub fn bounds_in(&self, columns: (i32, i32)) -> Option<(i32, i32, i32, i32)> {
        let (c0, c1) = (columns.0.max(0), columns.1.min(self.w - 1));
        let mut seen = (0..self.h)
            .flat_map(|y| (c0..=c1).map(move |x| (x, y)))
            .filter(|&(x, y)| self.get(x, y).is_some());
        let first = seen.next()?;
        Some(seen.fold(
            (first.0, first.1, first.0, first.1),
            |(x0, y0, x1, y1), (x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
        ))
    }

    /// Draws a one-pixel line, both ends included, with the pixels `fixed::line_points`
    /// would give. Only the part inside the sprite is walked, so far-off ends cost nothing.
    pub fn line(&mut self, p0: (i32, i32), p1: (i32, i32), colour: Rgb) {
        let steep =
            (i64::from(p1.1) - i64::from(p0.1)).abs() > (i64::from(p1.0) - i64::from(p0.0)).abs();
        let swap = |pt: (i32, i32)| if steep { (pt.1, pt.0) } else { pt };
        let (from, to) = (swap(p0), swap(p1));
        let extent = i128::from(if steep { self.h } else { self.w });
        let (x0, y0) = (i128::from(from.0), i128::from(from.1));
        let dx = (i128::from(to.0) - x0).abs();
        let dy = (i128::from(to.1) - y0).abs();
        let sx = if to.0 < from.0 { -1 } else { 1 };
        let sy = if to.1 < from.1 { -1 } else { 1 };
        // Step k of Bresenham's walk along the long axis sits at this many steps along the
        // short one; it matches the error-term walk of `line_points` exactly.
        let (first, last) = if sx > 0 {
            (-x0, extent - 1 - x0)
        } else {
            (x0 + 1 - extent, x0)
        };
        for step in first.max(0)..=last.min(dx) {
            let minor = if dx == 0 {
                0
            } else {
                (2 * dy * step + dx) / (2 * dx)
            };
            let (px, py) = swap_back(steep, x0 + sx * step, y0 + sy * minor);
            if let (Ok(px), Ok(py)) = (i32::try_from(px), i32::try_from(py)) {
                self.put(px, py, colour);
            }
        }
    }

    /// Fills the polygon and draws its outline in the same colour, as PIL does with
    /// equal fill and outline. A corner `(x, y)` in `Fx` is the centre of pixel
    /// `(round(x), round(y))`, for fill and outline alike.
    pub fn polygon(&mut self, pts: &[(Fx, Fx)], c: Rgb) {
        let (w, h) = (self.w, self.h);
        let shifted = clip_rows(pts, i64::from(h));
        polygon_spans(&shifted, &mut |y, x0, x1| {
            if y < 0 || y >= h {
                return;
            }
            for x in x0.max(0)..=x1.min(w - 1) {
                self.put(x, y, c);
            }
        });
        for (&p, &q) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            self.line((round(p.0), round(p.1)), (round(q.0), round(q.1)), c);
        }
    }

    /// The mirror image left to right.
    #[must_use]
    pub fn flip_h(&self) -> Sprite {
        let mut out = Sprite::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                if let Some(c) = self.get(x, y) {
                    out.put(self.w - 1 - x, y, c);
                }
            }
        }
        out
    }

    /// FNV-1a 64 over the pixels as r, g, b, a bytes (transparent is 0, 0, 0, 0).
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for p in &self.px {
            let bytes = p.map_or([0; 4], |c| [c.r, c.g, c.b, 255]);
            for b in bytes {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        h
    }
}

/// `(x, y)` back from the transposed frame `line` walks in.
fn swap_back(steep: bool, x: i128, y: i128) -> (i128, i128) {
    if steep { (y, x) } else { (x, y) }
}

/// One Sutherland-Hodgman pass: keeps the part of `pts` on the `keep` side of the row `edge`.
fn clip_edge(pts: &[(i64, i64)], edge: i64, keep: fn(i64, i64) -> bool) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    for (&p, &q) in pts.iter().zip(pts.iter().cycle().skip(1)) {
        if keep(p.1, edge) {
            out.push(p);
        }
        if keep(p.1, edge) != keep(q.1, edge) {
            let (px, py) = (i128::from(p.0), i128::from(p.1));
            let (qx, qy) = (i128::from(q.0), i128::from(q.1));
            let x = px + (qx - px) * (i128::from(edge) - py) / (qy - py);
            out.push((i64::try_from(x).unwrap_or(p.0), edge));
        }
    }
    out
}

/// `pts` moved by half a pixel (so a pixel's centre is a whole corner coordinate, like the
/// outline) and cut to the rows near a sprite `h` rows high, so a corner billions of pixels
/// away costs no more than one at the edge. Rows inside the sprite are unaffected beyond
/// the rounding of the new corners to 1/256 pixel.
fn clip_rows(pts: &[(Fx, Fx)], h: i64) -> Vec<(Fx, Fx)> {
    let half = i64::from(HALF);
    let moved: Vec<(i64, i64)> = pts
        .iter()
        .map(|&(x, y)| (i64::from(x) + half, i64::from(y) + half))
        .collect();
    let top = clip_edge(&moved, -256, |y, e| y >= e);
    let both = clip_edge(&top, (h + 1) * 256, |y, e| y <= e);
    let sat = |v: i64| Fx::try_from(v).unwrap_or(if v < 0 { Fx::MIN } else { Fx::MAX });
    both.into_iter().map(|(x, y)| (sat(x), sat(y))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fixed::{fx, line_points};

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
    const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

    fn count(s: &Sprite) -> usize {
        s.pixels().iter().flatten().count()
    }

    #[test]
    fn the_painted_bounds_are_the_box_of_the_painted_pixels_only() {
        let mut s = Sprite::new(10, 8);
        assert_eq!(s.bounds(), None);
        s.put(4, 3, RED);
        assert_eq!(s.bounds(), Some((4, 3, 4, 3)));
        s.put(2, 6, RED);
        s.put(7, 1, BLACK);
        assert_eq!(s.bounds(), Some((2, 1, 7, 6)));
        // Turned round, the box is the mirror image of the same pixels.
        assert_eq!(s.flip_h().bounds(), Some((2, 1, 7, 6)));
        let mut lop = Sprite::new(10, 8);
        lop.put(1, 0, RED);
        lop.put(3, 5, RED);
        assert_eq!(lop.bounds(), Some((1, 0, 3, 5)));
        assert_eq!(lop.flip_h().bounds(), Some((6, 0, 8, 5)));
    }

    #[test]
    fn the_bounds_in_columns_leave_out_the_pixels_of_other_columns() {
        let mut s = Sprite::new(10, 8);
        assert_eq!(s.bounds_in((0, 9)), None);
        s.put(2, 6, RED);
        s.put(4, 3, RED);
        s.put(8, 0, BLACK);
        assert_eq!(s.bounds_in((0, 9)), s.bounds());
        assert_eq!(s.bounds_in((2, 4)), Some((2, 3, 4, 6)));
        assert_eq!(s.bounds_in((3, 7)), Some((4, 3, 4, 3)));
        assert_eq!(s.bounds_in((5, 7)), None);
        // Columns outside the sprite are ignored and a backwards range holds nothing.
        assert_eq!(s.bounds_in((-5, 20)), s.bounds());
        assert_eq!(s.bounds_in((4, 2)), None);
    }

    #[test]
    fn put_get_round_trip_and_bounds() {
        let mut s = Sprite::new(3, 2);
        assert_eq!(s.get(1, 1), None);
        s.put(1, 1, RED);
        assert_eq!(s.get(1, 1), Some(RED));
        for (x, y) in [(-1, 0), (0, -1), (3, 0), (0, 2), (i32::MAX, 0)] {
            s.put(x, y, RED);
            assert_eq!(s.get(x, y), None);
        }
        assert_eq!(count(&s), 1);
        assert_eq!(s.pixels().len(), 6);
    }

    #[test]
    fn negative_size_is_empty() {
        let s = Sprite::new(-4, 5);
        assert_eq!((s.width(), s.height(), s.pixels().len()), (0, 5, 0));
    }

    #[test]
    fn row_major_layout() {
        let mut s = Sprite::new(3, 2);
        s.put(2, 0, RED);
        assert_eq!(s.pixels()[2], Some(RED));
        s.put(0, 1, RED);
        assert_eq!(s.pixels()[3], Some(RED));
    }

    #[test]
    fn line_hits_endpoints_with_expected_count() {
        let mut s = Sprite::new(10, 10);
        s.line((1, 1), (8, 4), RED);
        assert_eq!(s.get(1, 1), Some(RED));
        assert_eq!(s.get(8, 4), Some(RED));
        assert_eq!(count(&s), 8);
    }

    #[test]
    fn triangle_covers_counted_pixels() {
        let mut s = Sprite::new(6, 6);
        s.polygon(&[(fx(0), fx(0)), (fx(4), fx(0)), (fx(0), fx(4))], RED);
        // Pixel i is centred on coordinate i. Fill: x + y < 4 (right and bottom edges
        // are outside), rows of 4, 3, 2, 1. Outline adds the top and left edges and the
        // diagonal (4,0) (3,1) (2,2) (1,3) (0,4), so every row gains its diagonal pixel.
        let rows: [&[i32]; 6] = [
            &[0, 1, 2, 3, 4],
            &[0, 1, 2, 3],
            &[0, 1, 2],
            &[0, 1],
            &[0],
            &[],
        ];
        for (y, xs) in (0..).zip(rows) {
            for x in 0..6 {
                assert_eq!(s.get(x, y).is_some(), xs.contains(&x), "{x},{y}");
            }
        }
    }

    #[test]
    fn sliver_outline_matters() {
        let mut s = Sprite::new(6, 6);
        // Too thin for most pixel centres; the outline still draws every edge.
        s.polygon(&[(fx(1), fx(1)), (fx(1) + 20, fx(1)), (fx(1), fx(5))], RED);
        assert_eq!(s.get(1, 1), Some(RED));
        assert_eq!(s.get(1, 5), Some(RED));
        assert_eq!(s.get(1, 3), Some(RED));
        assert_eq!(s.get(1, 2), Some(RED));
    }

    #[test]
    fn polygon_clips_to_sprite() {
        let mut s = Sprite::new(3, 3);
        let big = [
            (fx(-5), fx(-5)),
            (fx(9), fx(-5)),
            (fx(9), fx(9)),
            (fx(-5), fx(9)),
        ];
        s.polygon(&big, RED);
        assert_eq!(count(&s), 9);
    }

    #[test]
    fn flip_mirrors_and_is_an_involution() {
        let mut s = Sprite::new(4, 2);
        s.put(0, 0, RED);
        s.put(1, 1, BLACK);
        let f = s.flip_h();
        assert_eq!(f.get(3, 0), Some(RED));
        assert_eq!(f.get(2, 1), Some(BLACK));
        assert_eq!(f.get(0, 0), None);
        assert_eq!(count(&f), 2);
        assert_eq!(f.flip_h(), s);
    }

    #[test]
    fn checksum_pinned_and_sensitive_to_transparency() {
        let mut s = Sprite::new(2, 2);
        s.put(0, 0, RED);
        s.put(1, 0, BLACK);
        s.put(0, 1, RED);
        assert_eq!(s.checksum(), 14_086_388_746_095_713_480);
        assert_eq!(s.get(0, 0), Some(RED));
        assert_eq!(s.get(1, 0), Some(BLACK));
        assert_eq!(s.get(0, 1), Some(RED));
        assert_eq!(s.get(1, 1), None);
        let mut t = s.clone();
        t.put(1, 1, BLACK);
        assert_ne!(t.checksum(), s.checksum());
    }

    #[test]
    fn diagonal_edged_shapes_have_no_gaps() {
        let mut s = Sprite::new(16, 8);
        // A trapezoid with slanted sides, corners at odd fractions.
        let trap = [
            (fx(2) + 40, fx(0)),
            (fx(13) + 90, fx(0)),
            (fx(15), fx(7)),
            (fx(0), fx(7)),
        ];
        s.polygon(&trap, RED);
        for y in 0..8 {
            let xs: Vec<i32> = (0..16).filter(|&x| s.get(x, y).is_some()).collect();
            let (lo, hi) = (xs[0], xs[xs.len() - 1]);
            assert_eq!(i32::try_from(xs.len()), Ok(hi - lo + 1), "row {y}: {xs:?}");
        }
    }

    #[test]
    fn line_matches_line_points_when_clipped() {
        let ends = [(-3, -2), (7, 4), (12, -5), (2, 9), (-4, 3), (5, 5)];
        for &a in &ends {
            for &b in &ends {
                let mut s = Sprite::new(8, 6);
                s.line(a, b, RED);
                let mut want = Sprite::new(8, 6);
                line_points(a, b, &mut |x, y| want.put(x, y, RED));
                assert_eq!(s, want, "{a:?} to {b:?}");
            }
        }
    }

    #[test]
    fn extreme_coordinates_finish_and_clip() {
        let mut s = Sprite::new(4, 4);
        s.line((i32::MIN, i32::MIN), (i32::MAX, i32::MAX), RED);
        assert_eq!(s.get(0, 0), Some(RED));
        assert_eq!(count(&s), 4);
        let mut t = Sprite::new(4, 4);
        t.line((i32::MIN, 2), (i32::MAX, 2), RED);
        assert_eq!(count(&t), 4);
        let mut u = Sprite::new(4, 4);
        u.line((i32::MIN, 100), (i32::MAX, 100), RED);
        assert_eq!(count(&u), 0);
        let mut v = Sprite::new(4, 4);
        let (lo, hi) = (i32::MIN, i32::MAX);
        v.polygon(&[(lo, lo), (hi, lo), (hi, hi), (lo, hi)], RED);
        assert_eq!(count(&v), 16);
        let mut far = Sprite::new(4, 4);
        far.polygon(&[(hi, hi - 5000), (hi - 5000, hi), (hi, hi)], RED);
        assert_eq!(count(&far), 0);
    }
}
