//! Fixed-point maths (ADR 0003): `Fx`, an `i32` in 1/256 units, a sin/cos table and `isqrt`.
//! Every result is computed with integers only, so a picture is bit-identical on every
//! platform and no float is ever cast to an integer.
//!
//! Must not know: sessions, files, cells.

mod tables;
#[cfg(test)]
mod tests;

use tables::SIN_QUARTER;

/// A fixed-point number in 1/256 units: `ONE` is 1.0.
pub type Fx = i32;
/// 1.0.
pub const ONE: Fx = 256;
/// 0.5.
pub const HALF: Fx = 128;
/// One full turn in radians, 2 pi rounded to 1/256 (`sin` and `cos` repeat exactly every `TAU`).
pub const TAU: Fx = 1608;

/// Table steps in a turn.
const STEPS: i64 = 1024;
/// A turn in 1/256 table steps: the phase unit `sin` interpolates in.
const TURN: i64 = STEPS * 256;

/// `n` as `Fx`, saturating at the `i32` bounds.
pub const fn fx(n: i32) -> Fx {
    n.saturating_mul(ONE)
}

/// `n / d` rounded to nearest, ties away from zero. `d` must not be 0.
fn div_round(n: i64, d: i64) -> i64 {
    let q = n / d;
    let r = n % d;
    if 2 * r.abs() < d.abs() {
        q
    } else if (n < 0) == (d < 0) {
        q + 1
    } else {
        q - 1
    }
}

/// `v` clamped into `i32`.
fn sat(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

/// `a * b`, rounded to nearest (ties away from zero), saturating at the `i32` bounds.
pub fn mul(a: Fx, b: Fx) -> Fx {
    sat(div_round(i64::from(a) * i64::from(b), i64::from(ONE)))
}

/// `a / b`, rounded to nearest (ties away from zero), saturating; 0 when `b` is 0.
pub fn div(a: Fx, b: Fx) -> Fx {
    if b == 0 {
        return 0;
    }
    sat(div_round(i64::from(a) * i64::from(ONE), i64::from(b)))
}

/// The nearest whole number to `a`, ties away from zero.
pub fn round(a: Fx) -> i32 {
    sat(div_round(i64::from(a), i64::from(ONE)))
}

/// The largest whole number not above `a`.
pub fn floor(a: Fx) -> i32 {
    a >> 8
}

/// The smallest whole number not below `a`.
pub fn ceil(a: Fx) -> i32 {
    (a >> 8) + i32::from(a & 0xff != 0)
}

/// Table step `i` of a sine wave of 1024 steps a turn, in 1/65536 units.
fn wave(i: i64) -> i64 {
    let i = i.rem_euclid(STEPS);
    let r = i % 256;
    let (at, sign) = match i / 256 {
        0 => (r, 1),
        1 => (256 - r, 1),
        2 => (r, -1),
        _ => (256 - r, -1),
    };
    let entry = usize::try_from(at).ok().and_then(|at| SIN_QUARTER.get(at));
    sign * entry.map_or(0, |&v| i64::from(v))
}

/// The sine at phase `p` (1/256 table steps), interpolated between table steps.
fn sin_phase(p: i64) -> Fx {
    let p = p.rem_euclid(TURN);
    let (i, frac) = (p / 256, p % 256);
    let (w0, w1) = (wave(i), wave(i + 1));
    // Kept exact in 1/(65536 * 256) units until the one final rounding, so that the
    // wave's mirror symmetries hold bit for bit after interpolation.
    sat(div_round(w0 * 256 + (w1 - w0) * frac, 65536))
}

/// `a` in radians as a phase in 1/256 table steps. TURN * k / TAU is never exactly half
/// way between integers (TAU = 8 * 201), so rounding makes the phase exactly odd in `a`
/// and exactly `TURN` larger for `a + TAU`.
fn phase(a: Fx) -> i64 {
    div_round(i64::from(a) * TURN, i64::from(TAU))
}

/// The sine of `a` radians, from a 1024-step table, linearly interpolated.
/// Exactly odd (`sin(-a) == -sin(a)`) and periodic in `TAU`; `sin(TAU / 4) == ONE`.
pub fn sin(a: Fx) -> Fx {
    sin_phase(phase(a))
}

/// The cosine of `a` radians, from the same table as `sin`.
/// Exactly even (`cos(-a) == cos(a)`) and periodic in `TAU`; `cos(0) == ONE`.
pub fn cos(a: Fx) -> Fx {
    sin_phase(phase(a) + TURN / 4)
}

/// The integer square root of `n`, rounded to nearest.
fn isqrt_round(n: u64) -> u64 {
    let r = n.isqrt();
    // (r + 1/2)^2 = r^2 + r + 1/4, so n rounds up exactly when n - r^2 > r.
    if n - r * r > r { r + 1 } else { r }
}

/// The square root of `a`, rounded to nearest; 0 for a negative `a`.
pub fn sqrt(a: Fx) -> Fx {
    let scaled = u64::try_from(a).unwrap_or(0) * 256;
    sat(i64::try_from(isqrt_round(scaled)).unwrap_or(i64::MAX))
}

/// The length of `(dx, dy)`, rounded to nearest, saturating at `i32::MAX`.
pub fn hypot(dx: Fx, dy: Fx) -> Fx {
    let (x, y) = (u64::from(dx.unsigned_abs()), u64::from(dy.unsigned_abs()));
    sat(i64::try_from(isqrt_round(x * x + y * y)).unwrap_or(i64::MAX))
}

/// `x` to the power `e`, for `x` in `0..=ONE` (clamped) and `e > 0`, within 2/256 of the
/// true power. `e <= 0` gives `ONE`. `pow_unit(ONE, e) == ONE` and `pow_unit(0, e) == 0`.
pub fn pow_unit(x: Fx, e: Fx) -> Fx {
    const Q: u32 = 32;
    const UNIT: u128 = 1 << Q;
    // x^(e/256) = (x^(1/256))^e: eight square roots, then e by squaring, all in Q32.
    let mut base = u128::try_from(x.clamp(0, ONE)).unwrap_or(0) << (Q - 8);
    for _ in 0..8 {
        base = (base << Q).isqrt();
    }
    let mut acc = UNIT;
    let mut k = u32::try_from(e).unwrap_or(0);
    while k > 0 {
        if k & 1 == 1 {
            acc = (acc * base + UNIT / 2) >> Q;
        }
        base = (base * base + UNIT / 2) >> Q;
        k >>= 1;
    }
    let fx = (acc + (1 << (Q - 9))) >> (Q - 8);
    i32::try_from(fx).unwrap_or(ONE)
}

/// Seconds since start for `t_ms`, wrapped every hour, rounded down to 1/256 s.
pub fn secs(t_ms: u64) -> Fx {
    let ms = t_ms % 3_600_000;
    i32::try_from(ms * 256 / 1000).unwrap_or(0)
}

/// `v` clamped into `0..=255`.
pub fn clamp_u8(v: i32) -> u8 {
    u8::try_from(v).unwrap_or(if v < 0 { 0 } else { u8::MAX })
}

/// Calls `visit(x, y)` for every point of the Bresenham line from `from` to `to`, both ends
/// included, in order: `max(|dx|, |dy|) + 1` points.
pub fn line_points(from: (i32, i32), to: (i32, i32), visit: &mut dyn FnMut(i32, i32)) {
    let (mut x, mut y) = from;
    let dx = (i64::from(to.0) - i64::from(x)).abs();
    let dy = -(i64::from(to.1) - i64::from(y)).abs();
    let sx = if to.0 < x { -1 } else { 1 };
    let sy = if to.1 < y { -1 } else { 1 };
    let mut err = dx + dy;
    loop {
        visit(x, y);
        if (x, y) == to {
            return;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Calls `f(y, x0, x1)` for every run of pixels inside the polygon `pts` (closed, `Fx`
/// corners), rows top to bottom and runs left to right, `x0..=x1` inclusive. A pixel is
/// inside when its centre is, by the even-odd rule; a centre on a top or left edge is
/// inside, on a bottom or right edge outside. Fewer than 3 corners give nothing.
pub fn polygon_spans(pts: &[(Fx, Fx)], f: &mut dyn FnMut(i32, i32, i32)) {
    if pts.len() < 3 {
        return;
    }
    let ys = pts.iter().map(|p| p.1);
    let (top, bottom) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
    let mut xs: Vec<i64> = Vec::new();
    for row in floor(top)..=floor(bottom) {
        let yc = i64::from(row) * 256 + 128;
        xs.clear();
        for (&p, &q) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            let (p, q) = if p.1 <= q.1 { (p, q) } else { (q, p) };
            let (px, py) = (i64::from(p.0), i64::from(p.1));
            let (qx, qy) = (i64::from(q.0), i64::from(q.1));
            if py <= yc && yc < qy {
                xs.push(px + ((yc - py) * (qx - px)).div_euclid(qy - py));
            }
        }
        xs.sort_unstable();
        for &[enter, leave] in xs.as_chunks::<2>().0 {
            // The first and last pixel whose centre x * 256 + 128 lies in [enter, leave).
            let x0 = sat((enter - 128 + 255).div_euclid(256));
            let x1 = sat((leave - 128 + 255).div_euclid(256) - 1);
            if x0 <= x1 {
                f(row, x0, x1);
            }
        }
    }
}
