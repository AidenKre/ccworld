//! The world's fixed geography and the camera in fixed point: which world point is land, and
//! the world to screen transform at both pixel sizes and at the size of a window, so every art
//! layer places things the same way. One-pixel differences from the float art are accepted (ADR
//! 0003).
//!
//! Must not know: sessions, files, cells, painting.

pub mod isles;
#[cfg(test)]
mod mask_tests;
mod tables;
#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::fixed::{Fx, ONE, TAU, cos, div, fx, hypot, mul, round, sin};

pub use tables::*;

/// The landmass number of every island of the open water (`isles`).
pub const ISLE: u8 = 5;

/// An ellipse in world units: centre and radii.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ellipse {
    /// Centre x.
    pub cx: Fx,
    /// Centre y.
    pub cy: Fx,
    /// Radius along x.
    pub rx: Fx,
    /// Radius along y.
    pub ry: Fx,
}

/// A house: its world position, width and wall colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct House {
    /// World x.
    pub x: Fx,
    /// World y.
    pub y: Fx,
    /// Width in world units.
    pub w: Fx,
    /// Wall colour.
    pub wall: Rgb,
}

/// The art's wobble weights (0.13, 0.1, 0.08) and the crag's wobble share (0.8), in 1/256.
const W1: Fx = 33;
/// See `W1`.
const W2: Fx = 26;
/// See `W1`.
const W3: Fx = 20;
/// See `W1`.
const CRAG_WOBBLE: Fx = 205;
/// 3.1 and 4.3 in 1/256, the divisors of the fine wobble term.
const D31: Fx = 794;
/// See `D31`.
const D43: Fx = 1101;

/// Whether the point is inside `e` grown by `grow`, with the coast pushed in by `w`.
pub fn inside(x: Fx, y: Fx, e: &Ellipse, w: Fx, grow: Fx) -> bool {
    let dx = div(x - e.cx, e.rx + grow);
    let dy = div(y - e.cy, e.ry + grow);
    mul(dx, dx) + mul(dy, dy) + w < ONE
}

/// A smooth pseudo-random offset that makes coasts irregular; the same point always gives
/// the same value.
pub fn wobble(x: Fx, y: Fx) -> Fx {
    let broad = mul(W1, mul(sin(div(x, fx(7)) + ONE), cos(div(y, fx(5)))));
    let diagonal = mul(W2, sin(div(x + y, fx(9))));
    let fine = mul(W3, sin(div(x, D31) + div(y, D43)));
    broad + diagonal + fine
}

/// Whether the point is near enough to `e` to be inside it however the coast wobbles. The
/// wobble is at most `W1 + W2 + W3`, under a third, so a point a quarter of a radius past the
/// ellipse's box is outside: there `1.25 * 1.25 - 79 / 256` is still over 1.
fn near(x: Fx, y: Fx, e: &Ellipse) -> bool {
    let within = |v: Fx, c: Fx, r: Fx| v.abs_diff(c) <= (r + r / 4).unsigned_abs();
    within(x, e.cx, e.rx) && within(y, e.cy, e.ry)
}

/// The furthest the wobble pushes a coast out of its ellipse, as a multiple of the radii in
/// 1/256: land is where `d * d + wobble < 1` and the wobble is at least `-(W1 + W2 + W3)`, so
/// `d` is under `sqrt(1 + 79 / 256)`, which is 1.144.
const COAST: Fx = 293;
/// How many points round a coast `clear_of_islets` measures to: under 4 units apart round the
/// widest islet.
const COAST_POINTS: i32 = 64;

/// Whether there are at least `gap` of water between every islet and a level hull reaching
/// `half` to either side of the point, however far that islet's coast wobbles out. A hull on an
/// islet is not clear.
pub fn clear_of_islets(x: Fx, y: Fx, half: Fx, gap: Fx) -> bool {
    ISLETS.iter().all(|e| clear_of(e, x, y, half, gap))
}

/// Whether the coast of `e`, however far it wobbles out, is `gap` or more from the level hull.
fn clear_of(e: &Ellipse, x: Fx, y: Fx, half: Fx, gap: Fx) -> bool {
    let along = |v: Fx| v.clamp(x - half, x + half);
    let (rx, ry) = (mul(e.rx, COAST), mul(e.ry, COAST));
    if (along(e.cx) - e.cx).abs() >= rx + gap || (y - e.cy).abs() >= ry + gap {
        return true;
    }
    !inside(along(e.cx), y, e, -(W1 + W2 + W3), 0)
        && (0..COAST_POINTS).all(|i| {
            let turn = TAU * i / COAST_POINTS;
            let (cx, cy) = (e.cx + mul(rx, cos(turn)), e.cy + mul(ry, sin(turn)));
            hypot(cx - along(cx), cy - y) >= gap
        })
}

/// [`land`] as `view` shows it: without the islands it leaves out ([`isles::Shown`]).
pub fn land_in(view: &View, x: Fx, y: Fx) -> Option<u8> {
    land_with(&mut isles::Lookup::new(isles::Shown::of(view)), x, y)
}

/// [`land`] with the islands `lookup` shows, for many points in a row: [`ISLE`] on one.
pub fn land_with(lookup: &mut isles::Lookup, x: Fx, y: Fx) -> Option<u8> {
    land(x, y).or_else(|| isle_land(lookup, x, y))
}

/// [`ISLE`] if an island of `lookup` covers the point.
fn isle_land(lookup: &mut isles::Lookup, x: Fx, y: Fx) -> Option<u8> {
    let isle = lookup.at(x, y)?;
    isle.covers(x, y).then_some(ISLE)
}

/// Which landmass of the home waters a world point is on: 0 for the home island, 1.. for
/// islets, `None` for sea. The bay is sea. The islands of the open water are not asked about:
/// which of them there are depends on the window ([`land_in`]).
pub fn land(x: Fx, y: Fx) -> Option<u8> {
    // Most points are open sea, and turning them away here saves every division and sine
    // below, which is nearly the whole cost of a land mask.
    if ![BODY, EAST_POINT]
        .iter()
        .chain(&ISLETS)
        .any(|e| near(x, y, e))
    {
        return None;
    }
    if inside(x, y, &BAY, 0, 0) {
        return None;
    }
    let w = wobble(x, y);
    if inside(x, y, &BODY, w, 0) || inside(x, y, &EAST_POINT, w, 0) {
        return Some(0);
    }
    (1u8..)
        .zip(ISLETS.iter())
        .find(|(_, e)| inside(x, y, e, w, 0))
        .map(|(i, _)| i)
}

/// Whether the point is on the crag the lighthouse stands on.
pub fn crag(x: Fx, y: Fx) -> bool {
    on_crag(x, y, &CRAG)
}

/// Whether the point is on the rock of the ellipse `e`, its edge a little rougher than a coast.
fn on_crag(x: Fx, y: Fx, e: &Ellipse) -> bool {
    inside(x, y, e, mul(CRAG_WOBBLE, wobble(x, y)), 0)
}

/// The camera: a fixed zoom at pixel multiplier `k`, with the screen's key rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    /// Pixel multiplier: 1 coarse, 2 fine.
    pub k: i32,
    /// World to screen scale in `Fx` (0.52 per pixel at k = 1).
    pub s: Fx,
    /// Picture width in pixels.
    pub w: i32,
    /// Picture height in pixels.
    pub h: i32,
    /// The horizon row.
    pub hz: i32,
    /// The last sea row.
    pub bottom: i32,
    /// The picture row of the island's anchor point, where `to_screen` puts world y = `CY`.
    pub anchor_y: i32,
}

/// The longest a shaft reaches, in pixels: 0.4 of the width of a picture of the full-density
/// area (540 cells, 1080 pixels across; record 0063).
pub const BEAM_REACH_MAX: i32 = 432;

impl View {
    /// The view for pixel multiplier `k`, clamped to 1..=2.
    pub fn new(k: i32) -> View {
        let k = k.clamp(1, 2);
        View {
            k,
            s: 133 * k,
            w: 272 * k,
            h: 160 * k,
            hz: 26 * k,
            bottom: 160 * k - 12 * k,
            anchor_y: 86 * k,
        }
    }

    /// The view of a window of `cols` x `rows` cells at one pixel per eighth of a cell: the
    /// picture is the whole window, `2 * cols` x `4 * rows` pixels, and the island keeps the
    /// size it has at 136 x 40 cells, so a bigger window shows more sea round it.
    pub fn sized(cols: u16, rows: u16) -> View {
        let (w, h) = (2 * i32::from(cols), 4 * i32::from(rows));
        let (hz, bottom) = (26, h - 12);
        View {
            k: 1,
            s: 133,
            w,
            h,
            hz,
            bottom,
            anchor_y: hz + (bottom - hz) * 60 / 122,
        }
    }

    /// The screen pixel a world point lands on.
    pub fn to_screen(&self, wx: Fx, wy: Fx) -> (i32, i32) {
        let x = fx(self.w / 2) + mul(wx - CX, self.s);
        let y = fx(self.anchor_y) + mul(wy - CY, self.s);
        (round(x), round(y))
    }

    /// A world length as a screen length of at least `lo`.
    pub fn len(&self, v: Fx, lo: i32) -> i32 {
        round(mul(v, self.s)).max(lo)
    }

    /// How far a lighthouse shaft reaches, in pixels: 0.4 of the width, and at most
    /// `BEAM_REACH_MAX`. Each turn of the beam rewrites the cells of both shafts, so a shaft
    /// that grew with the window would grow the bytes of a frame with its square.
    pub fn beam_reach(&self) -> i32 {
        (self.w * 2 / 5).min(BEAM_REACH_MAX)
    }

    /// The world point at the centre of a screen pixel's top-left corner.
    pub fn to_world(&self, x: i32, y: i32) -> (Fx, Fx) {
        (
            CX + div(fx(x - self.w / 2), self.s),
            CY + div(fx(y - self.anchor_y), self.s),
        )
    }

    /// Whether row `y` is open sea, clear of the horizon and the bottom edge.
    pub fn on_sea_row(&self, y: i32) -> bool {
        self.hz + 2 <= y && y < self.bottom - 2
    }

    /// The pixel size of one label cell.
    pub fn label_cell(&self) -> (i32, i32) {
        (2 * self.k, 4 * self.k)
    }
}

/// A stretch of one landmass in one row of a [`LandMask`].
#[derive(Clone, Copy, Debug)]
struct Stretch {
    /// The first column.
    from: i32,
    /// One past the last column.
    to: i32,
    /// The landmass.
    who: u8,
    /// Whether it is crag on the home island.
    crag: bool,
}

/// Which landmass and crag every screen pixel stands on, for rows `hz + 1 ..= bottom`. Only
/// the land is kept, as stretches, so the mask takes memory in proportion to the land.
#[derive(Clone, Debug)]
pub struct LandMask {
    /// Picture width.
    w: i32,
    /// First row held.
    y0: i32,
    /// Last row held.
    y1: i32,
    /// For each row held, where its stretches start in `stretches`, and one more entry for the
    /// end of the last.
    starts: Vec<u32>,
    /// The land, row by row, left to right, without overlap.
    stretches: Vec<Stretch>,
}

impl LandMask {
    /// Samples the world once for every pixel of `view`.
    pub fn new(view: &View) -> LandMask {
        let (y0, y1) = (view.hz + 1, view.bottom);
        let mut starts = vec![0];
        let mut stretches: Vec<Stretch> = Vec::new();
        let mut lookup = isles::Lookup::new(isles::Shown::of(view));
        for y in y0..=y1 {
            let mut open = false;
            for x in 0..view.w {
                let (wx, wy) = view.to_world(x, y);
                let Some(who) = land_with(&mut lookup, wx, wy) else {
                    open = false;
                    continue;
                };
                let ridge = |i: &isles::Isle| i.ridge().is_some_and(|e| on_crag(wx, wy, &e));
                let crag = match who {
                    0 => crag(wx, wy),
                    ISLE => lookup.at(wx, wy).is_some_and(ridge),
                    _ => false,
                };
                match stretches.last_mut() {
                    Some(s) if open && s.who == who && s.crag == crag => s.to = x + 1,
                    _ => {
                        stretches.push(Stretch {
                            from: x,
                            to: x + 1,
                            who,
                            crag,
                        });
                        open = true;
                    }
                }
            }
            starts.push(u32::try_from(stretches.len()).unwrap_or(u32::MAX));
        }
        LandMask {
            w: view.w,
            y0,
            y1,
            starts,
            stretches,
        }
    }

    /// The stretch of land the pixel is in, `None` for sea and for pixels outside the mask.
    fn stretch(&self, x: i32, y: i32) -> Option<&Stretch> {
        if !(0..self.w).contains(&x) || !(self.y0..=self.y1).contains(&y) {
            return None;
        }
        let row = usize::try_from(y - self.y0).ok()?;
        let at = |i: usize| usize::try_from(*self.starts.get(i)?).ok();
        let stretches = self.stretches.get(at(row)?..at(row + 1)?)?;
        let first = stretches.partition_point(|s| s.to <= x);
        stretches.get(first).filter(|s| s.from <= x)
    }

    /// The landmass under a pixel: `None` for sea and for pixels outside the mask.
    pub fn landmass(&self, x: i32, y: i32) -> Option<u8> {
        self.stretch(x, y).map(|s| s.who)
    }

    /// Whether the pixel is land; false outside the mask.
    pub fn is_land(&self, x: i32, y: i32) -> bool {
        self.landmass(x, y).is_some()
    }

    /// Whether the pixel is crag; false outside the mask.
    pub fn is_crag(&self, x: i32, y: i32) -> bool {
        self.stretch(x, y).is_some_and(|s| s.crag)
    }
}
