//! The sky, the sea and the aurora.
//!
//! Every function here is a pure function of the view and the time: each makes its own `Rng`
//! from a fixed seed, so a repaint never changes anything that is not meant to move.
//! The aurora never reaches the top bar's rows and nothing is drawn below the last sea row.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;

use std::sync::OnceLock;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas, mix};
use super::fixed::{Fx, HALF, ONE, TAU, div, fx, mul, pow_table, round, sin};
use super::geo::{ICE, LandMask, SKERRIES, SNOW, View};
use super::rng::{Rng, hash2};

/// Seed of the stars.
const SKY_SEED: u64 = 7;
/// Seed of the ridge's roughness.
const RIDGE_SEED: u64 = 8;
/// Seed of the swell streaks.
const SWELL_SEED: u64 = 11;
/// Rows of the top bar, per pixel multiplier: the aurora stays below them.
const BAR_ROWS: i32 = 4;
/// How many times slower than the art the aurora drifts. The scene repaints the sky every
/// 4 s, so each repaint moves the curtains about as far as a second did in the art. Every
/// rate divided by it stays a whole number, so the aurora still repeats every 1608 s.
const AURORA_SLOW: Fx = 4;
/// Streaks the swell has at 272 x 160 pixels with k = 1: a third fewer than the art's
/// 620 k^2 / s^0.6, because each one moves at every sea step and the repaint must leave most
/// of the picture alone.
const SWELL_AT_272_BY_122: u64 = 600;
/// Streaks of a fine picture (k = 2), which only the gallery paints.
const SWELL_FINE: u32 = 1580;
/// Stars in a sky 272 pixels across.
const STARS_AT_272: u64 = 60;
/// The largest picture, in cells, whose swell has full density: 540 x 160, the largest window
/// measured with a bench mean under 90,000 bytes a frame (80,536; record 0063). Past it a
/// streak outside the centred rectangle of this area is kept with the square of the odds this
/// area has against the picture's, so the far sea is animated more sparsely. The snowfall stops
/// growing at this area, the alarm beam at its width and the aurora holds longer past it, so
/// no window size passes the 100,000 byte mean (record 0063).
pub const FULL_DENSITY_CELLS: u64 = 86_400;
/// Pixels in a terminal cell, at one pixel per eighth of a cell (2 across, 4 down).
const CELL_PIXELS: u64 = 8;
/// The pixels of a picture of `FULL_DENSITY_CELLS` cells: the area past which the swell is
/// thinned and the snowfall stops growing.
pub const FULL_DENSITY_PIXELS: u64 = FULL_DENSITY_CELLS * CELL_PIXELS;
/// Seconds the sky, sea and aurora hold between repaints, starting from 0; it divides the
/// clock's period. A repaint changes about half the cells of the picture, so at one a second
/// it alone took ambient churn past 10%.
pub const SEA_STEP_S: u64 = 4;
/// The width in pixels up to which the aurora is repainted at every sea step: 1080 cells.
/// Each step rewrites a strip of cells per column, so past this width the aurora holds for
/// one more step for each further width, and its bytes a frame stop growing (record 0063).
const AURORA_FULL_WIDTH: i64 = 2160;
/// Seconds the swell takes to drift k pixels east: 3, so it wraps round the 272 k pixel
/// width every 816 s, which divides the scene clock's 54672 s.
const SWELL_SECS_PER_PX: Fx = 3;

/// `n / d` as an `Fx`.
fn frac(n: i32, d: i32) -> Fx {
    div(fx(n), fx(d))
}

/// A table index for a fraction, clamped to 0..=`ONE`.
fn idx(q: Fx) -> usize {
    usize::try_from(q.clamp(0, ONE)).unwrap_or(0)
}

/// An `Alpha` from an `Fx` opacity, clamped to 0..=`ONE`.
fn alpha(a: Fx) -> Alpha {
    Alpha::try_from(a.clamp(0, ONE)).unwrap_or(0)
}

/// Paints the sky band with its stars, moon and ridge, the aurora, the sea with the aurora's
/// glints, and the swell, at time `t` (seconds), over every row down to `view.bottom`.
pub fn paint_sky_and_sea(c: &mut Canvas, view: &View, t: Fx) {
    sky(c, view);
    let held = aurora_time(view, t);
    aurora(c, view, held);
    stars(c, view);
    moon(c, view);
    ridge(c, view);
    sea(c, view, held);
    swell(c, view, t);
}

/// Sea steps the aurora of `v` holds between repaints: 1 up to `AURORA_FULL_WIDTH` pixels
/// across, then one more for each further `AURORA_FULL_WIDTH`.
pub fn aurora_hold(v: &View) -> u64 {
    let w = i64::from(v.w).max(1);
    u64::try_from((w + AURORA_FULL_WIDTH - 1) / AURORA_FULL_WIDTH).unwrap_or(1)
}

/// `t` rounded down to the start of the aurora's hold, so a wide sky repaints the aurora and
/// the glints it casts on the sea as one that is no wider would.
fn aurora_time(v: &View, t: Fx) -> Fx {
    let hold = fx(i32::try_from(SEA_STEP_S * aurora_hold(v)).unwrap_or(i32::MAX));
    t - t.rem_euclid(hold)
}

/// The curtains' brightness (0..=`ONE`) above column `u` (pixels at k = 1), drifting with `t`.
fn curtain(u: Fx, t: Fx) -> Fx {
    let sway = 3 * sin(u / 10 + t / (4 * AURORA_SLOW));
    HALF + mul(HALF, sin(mul(u, 218) + sway + mul(t, 154 / AURORA_SLOW)))
}

/// The night sky's gradient.
fn sky(c: &mut Canvas, v: &View) {
    c.vgrad(
        0,
        v.hz,
        &[(0, Rgb::new(4, 6, 20)), (256, Rgb::new(14, 24, 50))],
    );
}

/// Stars over the aurora, so a star never pushes a lit pixel past the snow's brightness.
fn stars(c: &mut Canvas, v: &View) {
    let mut rng = Rng::new(SKY_SEED);
    let star = Rgb::new(205, 214, 238);
    for _ in 0..star_count(v) {
        let x = rng.range(0, v.w);
        let y = rng.range(5 * v.k, v.hz - 6 * v.k);
        c.blend(x, y, star, alpha(rng.range(51, 205)));
    }
}

/// Stars of `v`: 60 at 272 pixels across, in proportion to the width, so a wider sky is as
/// thick with them; a fine picture (k = 2) has them times k again.
pub fn star_count(v: &View) -> u32 {
    let n = STARS_AT_272 * u64::try_from(v.w * v.k).unwrap_or(0) / 272;
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The moon's crescent, in front of the aurora.
fn moon(c: &mut Canvas, v: &View) {
    // Radii in tenths of a pixel: the disc is 4.2k, the bite out of it 3.6k centred (2.2k, k).
    let k = v.k;
    for dy in -4 * k..=4 * k {
        for dx in -4 * k..=4 * k {
            let (x10, y10) = (10 * dx, 10 * dy);
            let (bx, by) = (x10 - 22 * k, y10 - 10 * k);
            let in_disc = x10 * x10 + y10 * y10 <= 42 * k * 42 * k;
            if in_disc && bx * bx + by * by > 36 * k * 36 * k {
                c.set(226 * k + dx, 10 * k + dy, Rgb::new(238, 236, 216));
            }
        }
    }
}

/// The aurora's two fall-off curves, built once: they depend on nothing, and building them
/// took a tenth of a sea step's time.
fn curves() -> &'static ([Fx; 257], [Fx; 257]) {
    static CURVES: OnceLock<([Fx; 257], [Fx; 257])> = OnceLock::new();
    CURVES.get_or_init(|| (pow_table(282), pow_table(358)))
}

/// The green-to-violet curtains above the horizon, from under the top bar down to the ridge.
fn aurora(canvas: &mut Canvas, v: &View, t: Fx) {
    let (to_violet, fade) = curves();
    let (green, violet) = (Rgb::new(50, 235, 150), Rgb::new(130, 80, 210));
    for x in 0..v.w {
        let u = frac(x, v.k);
        let hem = mul(
            fx(19) + 3 * sin(u / 38 + mul(t, 51 / AURORA_SLOW)) + 2 * sin(u / 14 + 333),
            fx(v.k),
        );
        let height = mul(fx(13) + 4 * sin(u / 26 + 512), fx(v.k));
        let env = 90
            + mul(
                166,
                HALF + mul(HALF, sin(u / 42 + 102 + mul(t, 38 / AURORA_SLOW))),
            );
        let strength = mul(mul(env, 115 + mul(141, curtain(u, t))), 218);
        for i in 0..(height >> 8) {
            let up = div(fx(i), height);
            let bright = mul(fade[idx(ONE - up)], strength);
            let row = (hem >> 8) - i;
            if row >= BAR_ROWS * v.k {
                canvas.add(
                    x,
                    row,
                    mix(green, violet, alpha(to_violet[idx(up)])),
                    alpha(bright / 8 * 8),
                );
            }
        }
    }
}

/// The mountain ridge along the horizon, its taller peaks lit on top.
fn ridge(c: &mut Canvas, v: &View) {
    let mut rng = Rng::new(RIDGE_SEED);
    for x in 0..v.w {
        let u = frac(x, v.k);
        let rough = mul(141, sin(u / 23 + 256).abs())
            + mul(77, sin(mul(u, 26) + 512).abs())
            + mul(38, rng.unit());
        let hgt = mul(fx(3) + 8 * rough, fx(v.k));
        let top = v.hz - round(hgt);
        for y in top..v.hz {
            let lit = hgt > 1664 * v.k && fx(y) < fx(top) + hgt - 1408 * v.k;
            let col = if lit {
                Rgb::new(124, 142, 180)
            } else {
                Rgb::new(16, 24, 44)
            };
            c.set(x, y, col);
        }
    }
}

/// The sea gradient and the aurora's green glints on it.
fn sea(c: &mut Canvas, v: &View, t: Fx) {
    let stops = [
        (0, Rgb::new(14, 40, 64)),
        (77, Rgb::new(9, 27, 50)),
        (256, Rgb::new(5, 14, 32)),
    ];
    c.vgrad(v.hz, v.bottom + 1, &stops);
    // The glints of a row fade the same in every column, and a division costs more than the
    // glint it scales.
    let rows: Vec<(i32, Fx)> = (v.hz + 1..v.hz + 46 * v.k)
        .step_by(2)
        .map(|y| (y, ONE - frac(y - v.hz, 50 * v.k)))
        .collect();
    for x in 0..v.w {
        let glint = curtain(frac(x, v.k), t);
        for &(y, falloff) in &rows {
            // Quantised, so a sea step leaves most glints unchanged and the repaint is calm.
            let a = mul(mul(glint, falloff), 51) / 17 * 17;
            c.add(x + (y / 2) % 3 - 1, y, Rgb::new(30, 150, 104), alpha(a));
        }
    }
}

/// Swell streaks of `v` at full density: 600 at 272 x 160 pixels, in proportion to the sea's
/// area (width times the rows from the horizon to the last sea row, 122 there).
pub fn swell_count(v: &View) -> u32 {
    if v.k != 1 {
        return SWELL_FINE;
    }
    let sea = u64::try_from(v.bottom - v.hz).unwrap_or(0);
    let n = SWELL_AT_272_BY_122 * u64::try_from(v.w).unwrap_or(0) * sea / (272 * 122);
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The centred rectangle of `FULL_DENSITY_CELLS` cells in a picture of `v`'s shape, as
/// `(x0, y0, x1, y1)` in pixels; `None` when the picture is no larger than that.
fn full_density_box(v: &View) -> Option<(i32, i32, i32, i32)> {
    let (w, h) = (u64::try_from(v.w).ok()?, u64::try_from(v.h).ok()?);
    let (area, full) = (w * h, FULL_DENSITY_PIXELS);
    if area <= full {
        return None;
    }
    // Each side shrinks by the square root of the ratio, so the areas keep it.
    let side = |n: u64| i32::try_from((n * n * full / area).isqrt()).unwrap_or(0);
    let (bw, bh) = (side(w), side(h));
    let (x0, y0) = ((v.w - bw) / 2, (v.h - bh) / 2);
    Some((x0, y0, x0 + bw, y0 + bh))
}

/// Whether streak `i`, whose left end is at `at`, is drawn: always inside the full-density
/// rectangle `full`, and outside it with the square of the odds of that rectangle's area to
/// the picture's (two draws, both of which must pass), drawn from the streak's number so the
/// same streaks stay. The square, because with the odds themselves the streaks kept outside
/// grew to as many as the rectangle holds and, with the snow, passed the byte budget on an
/// open sea (record 0063). The streak's own random draws are
/// made either way, so a picture within the full-density area is what it always was.
fn streak_kept(v: &View, full: Option<(i32, i32, i32, i32)>, i: u32, at: (i32, i32)) -> bool {
    let Some((x0, y0, x1, y1)) = full else {
        return true;
    };
    if (x0..x1).contains(&at.0) && (y0..y1).contains(&at.1) {
        return true;
    }
    let area = u64::try_from(v.w * v.h).unwrap_or(1);
    let id = i32::try_from(i).unwrap_or(0);
    let passes = |n| (u64::from(hash2(SWELL_SEED, id, n)) * area) >> 32 < FULL_DENSITY_PIXELS;
    passes(1) && passes(2)
}

/// One swell streak: its left end, its length and whether it is a dark one.
struct Streak {
    /// Left end (x) and row (y), in pixels.
    at: (i32, i32),
    /// Length in pixels.
    len: i32,
    /// Whether the streak is dark rather than light.
    dark: bool,
}

/// The streaks of the swell drifted east by `drift` pixels that are kept, each with its number
/// among all the streaks, which is what decides whether it is thinned.
fn streaks(v: &View, drift: i32) -> impl Iterator<Item = (u32, Streak)> + '_ {
    let mut rng = Rng::new(SWELL_SEED);
    let full = full_density_box(v);
    (0..swell_count(v)).filter_map(move |i| {
        let row = rng.range(v.hz + 2, v.bottom);
        let left = (rng.range(0, v.w) + drift).rem_euclid(v.w);
        let len = round(mul(fx(rng.range(3, 9)), v.s)).max(2);
        let dark = rng.below(100) >= 72;
        streak_kept(v, full, i, (left, row)).then_some((
            i,
            Streak {
                at: (left, row),
                len,
                dark,
            },
        ))
    })
}

/// Short wave streaks that drift east k pixels every `SWELL_SECS_PER_PX` seconds.
fn swell(c: &mut Canvas, v: &View, t: Fx) {
    let drift = (t * v.k).div_euclid(fx(SWELL_SECS_PER_PX));
    for (
        _,
        Streak {
            at: (left, row),
            len,
            dark,
        },
    ) in streaks(v, drift)
    {
        let col = if dark {
            Rgb::new(3, 9, 22)
        } else {
            Rgb::new(60, 98, 134)
        };
        let op = alpha(41 + 56 * (row - v.hz) / (v.bottom - v.hz));
        c.hline(left + 1, left + len - 1, row, col, op);
        // The ends of a streak curl down a row.
        c.blend(left, row + 1, col, op);
        c.blend(left + len, row + 1, col, op);
    }
}

/// Blends `col` at `at` unless the pixel is land.
fn put(c: &mut Canvas, mask: &LandMask, at: (i32, i32), col: Rgb, a: Alpha) {
    if !mask.is_land(at.0, at.1) {
        c.blend(at.0, at.1, col, a);
    }
}

/// Paints the skerries and the drifting ice on open sea; never changes a land pixel.
pub fn paint_skerries(c: &mut Canvas, view: &View, mask: &LandMask) {
    paint_rocks(c, view, mask);
    paint_floes(c, view, mask);
}

/// Paints the skerries' rocks alone, as [`paint_skerries`] does.
pub fn paint_rocks(c: &mut Canvas, view: &View, mask: &LandMask) {
    for &(wx, wy, w0) in &SKERRIES {
        let (sx, sy) = view.to_screen(wx, wy);
        let w = view.len(w0, 4);
        let clear = view.on_sea_row(sy - 3) && view.on_sea_row(sy + 3);
        if !clear || mask.is_land(sx, sy) || mask.is_land(sx + w, sy) {
            continue;
        }
        let (rise, depth) = (view.len(563, 1), view.len(fx(3), 1));
        for i in 0..w {
            let arch = sin(i * (TAU / 2) / (w - 1));
            let top = sy - round(mul(fx(rise), arch));
            put(c, mask, (sx + i, top), SNOW, 256);
            for y in top + 1..sy + depth {
                let rock = if y < sy + depth - 1 {
                    Rgb::new(52, 58, 76)
                } else {
                    Rgb::new(26, 30, 44)
                };
                put(c, mask, (sx + i, y), rock, 256);
            }
            put(c, mask, (sx + i, sy + depth), Rgb::new(190, 208, 232), 128);
        }
    }
}

/// Paints the drifting ice alone, as [`paint_skerries`] does: thin floes lying on the water.
pub fn paint_floes(c: &mut Canvas, view: &View, mask: &LandMask) {
    for &(wx, wy, w0) in &ICE {
        let (x, y) = view.to_screen(wx, wy);
        let w = view.len(w0, 3);
        if !view.on_sea_row(y) || mask.is_land(x, y) || mask.is_land(x + w, y) {
            continue;
        }
        let rows = [
            (x, x + w, y, Rgb::new(206, 220, 240), 256),
            (x + 1, x + w - 1, y + 1, Rgb::new(150, 172, 208), 256),
            (x + 2, x + w, y + 2, Rgb::new(2, 6, 16), 77),
        ];
        for (x0, x1, row, col, a) in rows {
            for xx in x0..=x1 {
                put(c, mask, (xx, row), col, a);
            }
        }
    }
}
