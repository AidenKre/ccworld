//! Fixed-point maths (ADR 0003): `Fx`, an `i32` in 1/256 units, a sin/cos table and `isqrt`.
//! Every result is computed with integers only, so a picture is bit-identical on every
//! platform and no float is ever cast to an integer.
//!
//! The outputs are frozen: art checksums depend on every table entry and rounding rule
//! here, so changing any result needs a new decision record and re-pinned checksums.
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
/// Any `i32` angle is valid: callers need not wrap phases into one turn.
pub fn sin(a: Fx) -> Fx {
    sin_phase(phase(a))
}

/// The cosine of `a` radians, from the same table as `sin`.
/// Exactly even (`cos(-a) == cos(a)`) and periodic in `TAU`; `cos(0) == ONE`.
/// Any `i32` angle is valid: callers need not wrap phases into one turn.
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
/// About 144 ns a call (release, Apple silicon), some 40 times `sin`: per-pixel callers
/// build a `pow_table` once per exponent instead.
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

/// `pow_unit(x, e)` for every `x` in `0..=ONE`, indexed by `x`.
pub fn pow_table(e: Fx) -> [Fx; 257] {
    std::array::from_fn(|x| pow_unit(i32::try_from(x).unwrap_or(ONE), e))
}

/// The scene clock's wrap in milliseconds: 54672 s, about 15 hours, the least common multiple
/// of the aurora's 1608 s and the swell's 272 s. Every repeating animation period divides it,
/// so the wrap is an ordinary step.
pub const CLOCK_WRAP_MS: u64 = 54_672_000;

/// Seconds since start for `t_ms`, wrapped every `CLOCK_WRAP_MS`, rounded down to 1/256 s.
pub fn secs(t_ms: u64) -> Fx {
    let ms = t_ms % CLOCK_WRAP_MS;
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

/// Where the edge from `p` to `q` (with `p.1 < q.1`) crosses the row `yc`, rounded down.
fn cross_x(p: (Fx, Fx), q: (Fx, Fx), yc: i64) -> i64 {
    let (px, py) = (i128::from(p.0), i128::from(p.1));
    let (qx, qy) = (i128::from(q.0), i128::from(q.1));
    // Corners at opposite i32 bounds make this product reach 2^64, past i64.
    let x = px + ((i128::from(yc) - py) * (qx - px)).div_euclid(qy - py);
    i64::try_from(x).unwrap_or(i64::from(p.0))
}

/// Calls `f(y, x0, x1)` for every run of pixels inside the polygon `pts` (closed, `Fx`
/// corners), rows top to bottom and runs left to right, `x0..=x1` inclusive. A pixel is
/// inside when its centre is, by the even-odd rule; a centre on a top or left edge is
/// inside, on a bottom or right edge outside. Fewer than 3 corners give nothing.
/// The work is one pass over the corners per row of the polygon's height, off screen or
/// not, so callers clip corners to the canvas first.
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
            if i64::from(p.1) <= yc && yc < i64::from(q.1) {
                xs.push(cross_x(p, q, yc));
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

/// Tests for the rasterising helpers, kept here because with them `tests.rs` would pass the
/// 500-line file limit.
#[cfg(test)]
mod raster_tests {
    use super::*;

    /// Every point `line_points` visits from `a` to `b`, in order.
    fn line(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        line_points(a, b, &mut |x, y| out.push((x, y)));
        out
    }

    #[test]
    fn line_points_follows_bresenham() {
        assert_eq!(line((0, 0), (3, 1)), [(0, 0), (1, 0), (2, 1), (3, 1)]);
        assert_eq!(line((3, 1), (0, 0)), [(3, 1), (2, 1), (1, 0), (0, 0)]);
        assert_eq!(line((0, 0), (1, 3)), [(0, 0), (0, 1), (1, 2), (1, 3)]);
        assert_eq!(line((0, 0), (-2, -2)), [(0, 0), (-1, -1), (-2, -2)]);
        assert_eq!(line((5, -1), (5, 1)), [(5, -1), (5, 0), (5, 1)]);
        assert_eq!(line((-1, 4), (1, 4)), [(-1, 4), (0, 4), (1, 4)]);
        assert_eq!(line((2, 2), (2, 2)), [(2, 2)]);
    }

    #[test]
    fn line_points_visits_both_ends_one_step_at_a_time() {
        for a in [(0, 0), (2, -3)] {
            for bx in -6..=6 {
                for by in -6..=6 {
                    let b = (bx, by);
                    let pts = line(a, b);
                    let steps = (bx - a.0).abs().max((by - a.1).abs());
                    assert_eq!(
                        pts.len(),
                        usize::try_from(steps + 1).unwrap_or(0),
                        "{a:?} {b:?}"
                    );
                    assert_eq!(pts.first(), Some(&a));
                    assert_eq!(pts.last(), Some(&b));
                    for w in pts.windows(2) {
                        assert!((w[1].0 - w[0].0).abs() <= 1 && (w[1].1 - w[0].1).abs() <= 1);
                        assert_ne!(w[0], w[1]);
                    }
                }
            }
        }
    }

    #[test]
    fn line_points_survives_the_i32_bounds() {
        let pts = line((i32::MAX, i32::MIN), (i32::MAX - 2, i32::MIN + 1));
        assert_eq!(
            pts,
            [
                (i32::MAX, i32::MIN),
                (i32::MAX - 1, i32::MIN + 1),
                (i32::MAX - 2, i32::MIN + 1)
            ]
        );
    }

    /// Every span `polygon_spans` reports for `pts`, in order.
    fn spans(pts: &[(Fx, Fx)]) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::new();
        polygon_spans(pts, &mut |y, x0, x1| out.push((y, x0, x1)));
        out
    }

    #[test]
    fn polygon_spans_fills_a_triangle_by_pixel_centres() {
        let tri = [(0, 0), (fx(4), 0), (0, fx(4))];
        assert_eq!(spans(&tri), [(0, 0, 2), (1, 0, 1), (2, 0, 0)]);
    }

    #[test]
    fn polygon_spans_fills_a_square() {
        let square = [
            (fx(1), fx(1)),
            (fx(3), fx(1)),
            (fx(3), fx(3)),
            (fx(1), fx(3)),
        ];
        assert_eq!(spans(&square), [(1, 1, 2), (2, 1, 2)]);
    }

    #[test]
    fn polygon_spans_handles_negative_and_fractional_corners() {
        let rect = [(-384, -128), (384, -128), (384, 384), (-384, 384)];
        assert_eq!(spans(&rect), [(-1, -2, 0), (0, -2, 0)]);
    }

    #[test]
    fn polygon_spans_gives_one_span_per_inside_run() {
        let u = [
            (0, 0),
            (fx(6), 0),
            (fx(6), fx(3)),
            (fx(4), fx(3)),
            (fx(4), fx(1)),
            (fx(2), fx(1)),
            (fx(2), fx(3)),
            (0, fx(3)),
        ];
        assert_eq!(
            spans(&u),
            [(0, 0, 5), (1, 0, 1), (1, 4, 5), (2, 0, 1), (2, 4, 5)]
        );
    }

    #[test]
    fn polygon_spans_uses_even_odd() {
        let twice = [
            (0, 0),
            (fx(4), 0),
            (0, fx(4)),
            (0, 0),
            (fx(4), 0),
            (0, fx(4)),
        ];
        assert_eq!(spans(&twice), []);
    }

    #[test]
    fn cross_x_survives_corners_at_the_i32_bounds() {
        assert_eq!(
            cross_x((i32::MIN, i32::MIN), (i32::MAX, i32::MAX), 128),
            128
        );
        assert_eq!(
            cross_x((i32::MAX, i32::MIN), (i32::MIN, i32::MAX), 128),
            -129
        );
        assert_eq!(cross_x((i32::MIN, 0), (i32::MAX, 512), 384), 1_073_741_823);
    }

    #[test]
    fn polygon_spans_survives_corners_at_the_i32_bounds() {
        let wide = [(i32::MIN, 0), (i32::MAX, 0), (i32::MAX, fx(2))];
        assert_eq!(
            spans(&wide),
            [(0, -4_194_304, 8_388_607), (1, 4_194_304, 8_388_607)]
        );
        let full_width = [
            (i32::MIN, 0),
            (i32::MAX, 0),
            (i32::MAX, ONE),
            (i32::MIN, ONE),
        ];
        assert_eq!(spans(&full_width), [(0, -8_388_608, 8_388_607)]);
    }

    #[test]
    fn polygon_spans_of_too_few_points_is_empty() {
        assert_eq!(spans(&[]), []);
        assert_eq!(spans(&[(0, 0)]), []);
        assert_eq!(spans(&[(0, 0), (fx(4), fx(4))]), []);
        assert_eq!(spans(&[(0, 0), (fx(2), fx(2)), (fx(4), fx(4))]), []);
    }
}
