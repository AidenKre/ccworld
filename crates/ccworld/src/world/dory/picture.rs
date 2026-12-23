//! A dory as a picture to place over the cells: the box of the pixels it paints and, at a
//! cell's size, those pixels with how much of each is the boat's (docs/decisions/0180).
//!
//! Must not know: where a dory is, what covers it, how a picture reaches the screen.

use std::sync::OnceLock;

use ccworld_term::{Picture, Rgb};

use super::sprite;
use crate::world::canvas::Canvas;

#[cfg(test)]
mod tests;

/// Which picture a dory shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The boat's length in picture pixels: 7 or 13.
    pub size: i32,
    /// Whether the bow points right.
    pub right: bool,
}

/// A rectangle of picture pixels: left, top, width and height.
pub type Box2 = (i32, i32, i32, i32);

/// Room round the point a dory is placed at, more than any boat and its glow reach.
const AROUND: i32 = 24;

impl Look {
    /// How many looks there are.
    pub const COUNT: usize = 4;

    /// This look's number, under `COUNT`.
    pub fn index(self) -> usize {
        usize::from(self.size >= 13) * 2 + usize::from(self.right)
    }

    /// The box of the boat with its glow, as `(x, y)` from the point [`super::paint_dory`] is
    /// given and its size.
    pub fn bounds(self) -> Box2 {
        static KEPT: OnceLock<[Box2; Look::COUNT]> = OnceLock::new();
        let all = KEPT.get_or_init(|| {
            [(7, false), (7, true), (13, false), (13, true)]
                .map(|(size, right)| measure(Look { size, right }))
        });
        all[self.index()]
    }

    /// The pixels of [`Look::bounds`] in cells of `cell` device pixels, at that size, so that
    /// nothing scales them: one picture pixel is half a cell across and a quarter down, and
    /// where that is no whole number some are a device pixel wider than others.
    pub fn picture(self, cell: (u16, u16)) -> Picture {
        let (x, y, w, h) = self.bounds();
        let (dark, light) = painted(self, (-x, -y), (w, h));
        let across = |pixels: i32, per: u16, cells: i32| {
            u16::try_from((pixels * i32::from(per) + cells - 1) / cells).unwrap_or(0)
        };
        let (width, height) = (across(w, cell.0, 2), across(h, cell.1, 4));
        let mut rgba = Vec::with_capacity(usize::from(width) * usize::from(height) * 4);
        for py in 0..i32::from(height) {
            for px in 0..i32::from(width) {
                let at = (px * 2 / i32::from(cell.0), py * 4 / i32::from(cell.1));
                rgba.extend(pixel(&dark, &light, at));
            }
        }
        Picture {
            key: u8::try_from(self.index()).unwrap_or(0),
            width,
            height,
            rgba,
        }
    }
}

/// The dory painted over black and over white, at `at` on pictures of `size`: the difference
/// between the two tells how much of each pixel is the dory's.
fn painted(look: Look, at: (i32, i32), size: (i32, i32)) -> (Canvas, Canvas) {
    let on = |ground: Rgb| {
        let mut c = Canvas::new(size.0, size.1);
        c.rect((0, 0), (size.0 - 1, size.1 - 1), ground, 256);
        sprite::paint(&mut c, at, look.right, look.size);
        c
    };
    (on(Rgb::new(0, 0, 0)), on(Rgb::new(255, 255, 255)))
}

/// The red, green, blue and alpha that over black give `dark` at `at` and over white `light`.
fn pixel(dark: &Canvas, light: &Canvas, at: (i32, i32)) -> [u8; 4] {
    let b = dark.get(at.0, at.1).unwrap_or_default();
    let w = light.get(at.0, at.1).unwrap_or_default();
    let gap = |w: u8, b: u8| w.saturating_sub(b);
    let alpha = u8::MAX - gap(w.r, b.r).min(gap(w.g, b.g)).min(gap(w.b, b.b));
    let plain = |v: u8| {
        let v = u32::from(v) * 255 / u32::from(alpha.max(1));
        u8::try_from(v).unwrap_or(u8::MAX)
    };
    [plain(b.r), plain(b.g), plain(b.b), alpha]
}

/// The box of the pixels `look` paints at all.
fn measure(look: Look) -> Box2 {
    let side = 2 * AROUND;
    let (dark, light) = painted(look, (AROUND, AROUND), (side, side));
    let (mut x0, mut y0, mut x1, mut y1) = (side, side, 0, 0);
    for y in 0..side {
        for x in 0..side {
            if pixel(&dark, &light, (x, y))[3] > 0 {
                (x0, y0) = (x0.min(x), y0.min(y));
                (x1, y1) = (x1.max(x), y1.max(y));
            }
        }
    }
    (x0 - AROUND, y0 - AROUND, x1 - x0 + 1, y1 - y0 + 1)
}
