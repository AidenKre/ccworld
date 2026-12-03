//! Sprites: small pixel images placed on the canvas.
//!
//! Must not know: sessions, files, cells.

use super::fixed::{Fx, line_points, polygon_spans, round};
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

    /// Draws a one-pixel line, both ends included.
    pub fn line(&mut self, p0: (i32, i32), p1: (i32, i32), c: Rgb) {
        line_points(p0, p1, &mut |x, y| self.put(x, y, c));
    }

    /// Fills the polygon and draws its outline in the same colour, as PIL does with
    /// equal fill and outline; corners are rounded to pixels for the outline.
    pub fn polygon(&mut self, pts: &[(Fx, Fx)], c: Rgb) {
        let (w, h) = (self.w, self.h);
        polygon_spans(pts, &mut |y, x0, x1| {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fixed::fx;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
    const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

    fn count(s: &Sprite) -> usize {
        s.pixels().iter().flatten().count()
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
        // Hand count: fill gives rows of 3, 2, 1 pixels; the outline adds the top edge,
        // the left edge and the diagonal (4,0) (3,1) (2,2) (1,3) (0,4).
        let rows: [&[i32]; 6] = [&[0, 1, 2, 3, 4], &[0, 1, 3], &[0, 2], &[0, 1], &[0], &[]];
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
        let mut t = s.clone();
        t.put(1, 1, BLACK);
        assert_ne!(t.checksum(), s.checksum());
    }
}
