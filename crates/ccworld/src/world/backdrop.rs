//! The sky, the sea and the aurora.
//!
//! Every function here is a pure function of the view and the time: each makes its own `Rng`
//! from a fixed seed, so a repaint never changes anything that is not meant to move.
//! The aurora never reaches the top bar's rows and nothing is drawn below the last sea row.
//!
//! Must not know: sessions, files, cells.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas, mix};
use super::fixed::{Fx, HALF, ONE, TAU, div, fx, mul, pow_table, round, sin};
use super::geo::{ICE, LandMask, SKERRIES, SNOW, View};
use super::rng::Rng;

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
    aurora(c, view, t);
    stars(c, view);
    moon(c, view);
    ridge(c, view);
    sea(c, view, t);
    swell(c, view, t);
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
    for _ in 0..60 * v.k * v.k {
        let x = rng.range(0, v.w);
        let y = rng.range(5 * v.k, v.hz - 6 * v.k);
        c.blend(x, y, star, alpha(rng.range(51, 205)));
    }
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

/// The green-to-violet curtains above the horizon, from under the top bar down to the ridge.
fn aurora(canvas: &mut Canvas, v: &View, t: Fx) {
    let to_violet = pow_table(282);
    let fade = pow_table(358);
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
    for x in 0..v.w {
        let glint = curtain(frac(x, v.k), t);
        for y in (v.hz + 1..v.hz + 46 * v.k).step_by(2) {
            let falloff = ONE - frac(y - v.hz, 50 * v.k);
            // Quantised, so a sea step leaves most glints unchanged and the repaint is calm.
            let a = mul(mul(glint, falloff), 51) / 17 * 17;
            c.add(x + (y / 2) % 3 - 1, y, Rgb::new(30, 150, 104), alpha(a));
        }
    }
}

/// Short wave streaks that drift east k pixels every `SWELL_SECS_PER_PX` seconds.
fn swell(c: &mut Canvas, v: &View, t: Fx) {
    let mut rng = Rng::new(SWELL_SEED);
    // A third fewer streaks than the art's 620 k^2 / s^0.6: each one moves at every sea step,
    // and the repaint must leave most of the picture alone.
    let count = if v.k == 1 { 600 } else { 1580 };
    let drift = (t * v.k).div_euclid(fx(SWELL_SECS_PER_PX));
    for _ in 0..count {
        let row = rng.range(v.hz + 2, v.bottom);
        let left = (rng.range(0, v.w) + drift).rem_euclid(v.w);
        let len = round(mul(fx(rng.range(3, 9)), v.s)).max(2);
        let dark = rng.below(100) >= 72;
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
