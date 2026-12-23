//! The look of a ship whose prompt cache is going cold: a faceted block of ice crystal, like
//! quartz, that grows from the waterline up over the ship as its cold amount rises. A point of
//! crystal stands over every mast, the faces of each point are lit from the upper left, and a
//! few slow glints run over the points once the block has set. The ship stays visible through
//! the tint.
//!
//! Must not know: sessions, caches, how long is left, files, cells.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas};
use super::extent::Rect;
use super::fixed::Fx;
use super::geo::View;
use super::sprite::Sprite;

/// The amount at which a ship is fully encased.
pub const FULL: u16 = 256;
/// The amount from which the set crystal glints.
const GLINT_FROM: u16 = 192;
/// One glint cycle: a glint shows for `GLINT_ON_MS` of it, then the next point takes over.
const GLINT_MS: u64 = 1_800;
/// How long a glint shows.
const GLINT_ON_MS: u64 = 500;

/// Rows a point falls per column out from its tip: steep, so it reads as a crystal point.
const SLOPE: i32 = 3;
/// The lit face of a point, its left.
const LIGHT: Rgb = Rgb::new(168, 246, 255);
/// The shaded face, its right.
const DEEP: Rgb = Rgb::new(14, 92, 168);
/// A ridge, where two faces meet, and the top edge.
const EDGE: Rgb = Rgb::new(214, 252, 255);
/// The dark rim round the sides and the seams between points: it is what keeps the block
/// visible on pale sea ice.
const RIM: Rgb = Rgb::new(6, 52, 96);
/// The block's outline over dark water.
const GLOW: Rgb = Rgb::new(96, 214, 244);
/// A glint.
const GLINT: Rgb = Rgb::new(255, 255, 255);
/// How strongly a face tints what is inside: about half, so the ship shows through.
const FACE_A: Alpha = 128;
/// How strongly a face tints a saturated pixel (a lit port, a lantern): lightly, so it still
/// reads as what it is.
const BRIGHT_A: Alpha = 48;
/// The spread (largest minus smallest channel) from which a pixel counts as saturated.
const SATURATED: u8 = 120;

/// Which face of the crystal a pixel lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// Left of the point's tip.
    Lit,
    /// The tip's own column.
    Ridge,
    /// Right of the tip.
    Shaded,
    /// Half way between two tips.
    Seam,
    /// The block's front, under the points: lightly tinted, so the ship shows through.
    Front,
    /// A streak of light across the front.
    Sheen,
}

/// The crystal's outline over one ship, in canvas pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The first column.
    x0: i32,
    /// The top row of each column, from `x0`.
    tops: Vec<i32>,
    /// The face each column lies on.
    faces: Vec<Face>,
    /// The bottom row, a little under the waterline.
    bottom: i32,
    /// The row where the block ends and the points begin.
    roof: i32,
    /// The columns of the points' tips, left to right.
    tips: Vec<i32>,
}

impl Shape {
    /// The crystal round `sprite` drawn with its top-left corner at `at` on a view of scale
    /// `k`: every opaque column of the sprite is covered with `k` pixels to spare, a point
    /// stands over each mast, and the block reaches `k` rows under the sprite's bottom row.
    /// `None` for a sprite with nothing on it.
    pub fn around(sprite: &Sprite, at: (i32, i32), k: i32) -> Option<Shape> {
        let (w, h) = (sprite.width(), sprite.height());
        let heights: Vec<(i32, i32)> = (0..w)
            .filter_map(|x| (0..h).find(|&y| sprite.get(x, y).is_some()).map(|y| (x, y)))
            .collect();
        let (first, last) = (heights.first()?.0, heights.last()?.0);
        let pad = 3 * k;
        // The block itself covers the hull and the lower sails; only the masts rise above it.
        let roof = h - 1 - (h - 1 - heights.iter().map(|p| p.1).min()?) * 2 / 5;
        let x0 = first - k;
        let tops: Vec<i32> = (x0..=last + k)
            .map(|x| {
                let cone = heights
                    .iter()
                    .map(|&(cx, cy)| cy - pad + SLOPE * (x - cx).abs());
                cone.min().unwrap_or(roof).min(roof)
            })
            .collect();
        let points = peaks(&tops);
        let faces = (0..).zip(&tops).map(|(i, _)| face(&points, i)).collect();
        Some(Shape {
            x0: x0 + at.0,
            tops: tops.iter().map(|t| t + at.1).collect(),
            faces,
            bottom: at.1 + h - 1 + k,
            roof: at.1 + roof,
            tips: points.iter().map(|t| t + x0 + at.0).collect(),
        })
    }

    /// The box the grown crystal fills, inclusive, with the shape moved by `by`: its columns
    /// and the rows from its highest tip to its bottom.
    pub fn reach(&self, by: (i32, i32)) -> Rect {
        let n = i32::try_from(self.tops.len()).unwrap_or(0);
        Rect {
            x0: self.x0 + by.0,
            y0: self.tops.iter().copied().min().unwrap_or(self.roof) + by.1,
            x1: self.x0 + n - 1 + by.0,
            y1: self.bottom + by.1,
        }
    }

    /// The same crystal moved by `by`.
    #[cfg(test)]
    fn moved(&self, by: (i32, i32)) -> Shape {
        Shape {
            x0: self.x0 + by.0,
            tops: self.tops.iter().map(|t| t + by.1).collect(),
            faces: self.faces.clone(),
            bottom: self.bottom + by.1,
            roof: self.roof + by.1,
            tips: self.tips.iter().map(|t| t + by.0).collect(),
        }
    }

    /// The top row of column `x`, if the crystal has that column.
    fn top(&self, x: i32) -> Option<i32> {
        let i = usize::try_from(x - self.x0).ok()?;
        self.tops.get(i).copied()
    }

    /// The face of the pixel `(x, y)`: above the roof, the face of its point; below, the lit
    /// left side, the shaded right side or the front between them, `band` columns in from
    /// each end, with a streak of light falling across the front.
    fn face_at(&self, x: i32, y: i32, band: i32) -> Face {
        let i = x - self.x0;
        let n = i32::try_from(self.tops.len()).unwrap_or(0);
        if y < self.roof {
            let at = usize::try_from(i).ok();
            return at
                .and_then(|i| self.faces.get(i))
                .copied()
                .unwrap_or(Face::Front);
        }
        if i < band {
            Face::Lit
        } else if i >= n - band {
            Face::Shaded
        } else if (i - n / 4 - (self.bottom - y) / 2).abs() < band / 2 + 1 {
            Face::Sheen
        } else {
            Face::Front
        }
    }

    /// The rows the crystal has frozen at `amount`: the top of the ice, rising from the bottom
    /// row at 0 to over the highest tip at `FULL`.
    fn frozen_from(&self, amount: u16) -> i32 {
        let high = self.tops.iter().copied().min().unwrap_or(self.bottom);
        let span = self.bottom - high + 1;
        self.bottom + 1 - (span * i32::from(amount.min(FULL)) + 255) / i32::from(FULL)
    }
}

/// The columns whose top is higher than both neighbours' or level with one and higher than
/// the other: the tips of the points.
fn peaks(tops: &[i32]) -> Vec<i32> {
    let at = |i: i32| usize::try_from(i).ok().and_then(|i| tops.get(i).copied());
    (0..)
        .zip(tops)
        .filter(|&(i, &t)| {
            let left = at(i - 1).unwrap_or(i32::MAX);
            let right = at(i + 1).unwrap_or(i32::MAX);
            t < left && t <= right
        })
        .map(|(i, _)| i)
        .collect()
}

/// The face column `i` lies on, from the tips `tips` it falls between.
fn face(tips: &[i32], i: i32) -> Face {
    let left = tips.iter().rev().find(|&&t| t <= i);
    let right = tips.iter().find(|&&t| t >= i);
    match (left, right) {
        (Some(&l), _) if l == i => Face::Ridge,
        (Some(&l), Some(&r)) if 2 * i == l + r || 2 * i == l + r + 1 => Face::Seam,
        (Some(&l), Some(&r)) if 2 * i < l + r => Face::Shaded,
        (None, _) => Face::Lit,
        (_, None) => Face::Shaded,
        _ => Face::Lit,
    }
}

/// Encases a ship drawn with its top-left corner at `at` in the crystal `shape`, made by
/// [`Shape::around`] its sprite at `(0, 0)`, `amount` of the way up (`0..=FULL`; nothing at
/// 0). From `GLINT_FROM` on, a glint picked by `glint.0` (the ship's key) runs over the
/// points' tips at scene time `glint.1`.
pub fn paint_crystal(
    c: &mut Canvas,
    view: &View,
    shape: &Shape,
    at: (i32, i32),
    amount: u16,
    glint: (u64, Fx),
) {
    paint_block(c, view, shape, at, amount, None);
    if let Some(tip) = glint_at(shape, at, amount, glint) {
        paint_glint(c, tip);
    }
}

/// The block of [`paint_crystal`] without its glint. `pale` says whether the block's outline
/// is the dark one, for a pale ground, or the bright one; `None` reads each pixel's ground
/// off `c`, which a picture cut out of its ground cannot.
pub fn paint_block(
    c: &mut Canvas,
    view: &View,
    shape: &Shape,
    at: (i32, i32),
    amount: u16,
    pale: Option<bool>,
) {
    if amount == 0 {
        return;
    }
    let from = shape.frozen_from(amount);
    for (x, &top) in (shape.x0..).zip(&shape.tops) {
        let (left, right) = (shape.top(x - 1), shape.top(x + 1));
        let open = |side: Option<i32>, y: i32| side.is_none_or(|t| y < t);
        // The shape lies round (0, 0): only what touches the canvas is moved by `at`.
        let px = x + at.0;
        for y in top.max(from)..=shape.bottom {
            let py = y + at.1;
            let edge = y == top || y == from && amount < FULL;
            if edge {
                c.blend(px, py, EDGE, 230);
            } else if open(left, y) || open(right, y) || y == shape.bottom {
                rim(c, px, py, pale);
            } else {
                tint(c, px, py, shape.face_at(x, y, 2 * view.k));
            }
        }
    }
}

/// Whether a ground of colour `p` is pale enough for the dark outline.
pub fn is_pale(p: Rgb) -> bool {
    3 * u32::from(p.r) + 6 * u32::from(p.g) + u32::from(p.b) > 10 * 140
}

/// Outlines the block at `(x, y)`: dark over a light background such as sea ice, bright over
/// dark water, so the block's edge shows on either. `pale` says which, or the pixel does.
fn rim(c: &mut Canvas, x: i32, y: i32, pale: Option<bool>) {
    let Some(p) = c.get(x, y) else { return };
    let light = pale.unwrap_or_else(|| is_pale(p));
    c.blend(x, y, if light { RIM } else { GLOW }, 200);
}

/// Tints the pixel `(x, y)` with the colour of `face`, lightly where it is saturated.
fn tint(c: &mut Canvas, x: i32, y: i32, face: Face) {
    let Some(under) = c.get(x, y) else { return };
    let spread = under.r.max(under.g).max(under.b) - under.r.min(under.g).min(under.b);
    let strength = if spread >= SATURATED {
        BRIGHT_A
    } else {
        FACE_A
    };
    match face {
        Face::Lit => c.blend(x, y, LIGHT, strength),
        Face::Ridge => c.blend(x, y, EDGE, strength + 64),
        Face::Shaded => c.blend(x, y, DEEP, strength),
        Face::Seam => c.blend(x, y, RIM, strength),
        Face::Front => c.blend(x, y, LIGHT, strength * 3 / 4),
        Face::Sheen => c.blend(x, y, EDGE, strength),
    }
}

/// Where the glint of the crystal `shape` round a ship drawn at `at` shows at `amount`: the
/// middle of a small star at the tip that `glint.0` (the ship's key) picks at scene time
/// `glint.1`. `None` below `GLINT_FROM` and between glints.
pub fn glint_at(
    shape: &Shape,
    at: (i32, i32),
    amount: u16,
    glint: (u64, Fx),
) -> Option<(i32, i32)> {
    let n = u64::try_from(shape.tips.len()).unwrap_or(0);
    let ms = u64::try_from(glint.1).unwrap_or(0) * 1000 / 256 + glint.0 % 7 * 257;
    if amount < GLINT_FROM || n == 0 || ms % GLINT_MS >= GLINT_ON_MS {
        return None;
    }
    let pick = usize::try_from((ms / GLINT_MS + glint.0) % n).unwrap_or(0);
    let x = shape.tips[pick];
    let y = shape.top(x)? + 1;
    Some((x + at.0, y + at.1))
}

/// Draws a glint, a small star, with its middle at `at`.
pub fn paint_glint(c: &mut Canvas, (x, y): (i32, i32)) {
    c.blend(x, y, GLINT, 256);
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        c.blend(x + dx, y + dy, GLINT, 150);
    }
}
