//! Tests for `fixed`. Floats appear here only as the reference in tolerance checks.

use super::tables::SIN_QUARTER;
use super::*;

/// `v` in 1/256 units as a float, for tolerance checks.
fn real(v: Fx) -> f64 {
    f64::from(v) / 256.0
}

#[test]
fn constants_are_in_256ths() {
    assert_eq!(ONE, 256);
    assert_eq!(HALF, 128);
    assert_eq!(TAU, 1608);
    assert!((real(TAU) - std::f64::consts::TAU).abs() < 1.0 / 256.0);
}

#[test]
fn fx_scales_and_saturates() {
    assert_eq!(fx(0), 0);
    assert_eq!(fx(3), 768);
    assert_eq!(fx(-1), -256);
    assert_eq!(fx(8_388_607), 2_147_483_392);
    assert_eq!(fx(8_388_608), i32::MAX);
    assert_eq!(fx(-8_388_608), i32::MIN);
    assert_eq!(fx(-8_388_609), i32::MIN);
}

#[test]
fn mul_multiplies_exact_values() {
    assert_eq!(mul(fx(2), fx(3)), fx(6));
    assert_eq!(mul(fx(-2), fx(3)), fx(-6));
    assert_eq!(mul(fx(-2), fx(-3)), fx(6));
    assert_eq!(mul(HALF, HALF), 64);
    assert_eq!(mul(0, i32::MAX), 0);
}

#[test]
fn mul_rounds_ties_away_from_zero() {
    assert_eq!(mul(1, 127), 0);
    assert_eq!(mul(1, 128), 1);
    assert_eq!(mul(1, 129), 1);
    assert_eq!(mul(-1, 127), 0);
    assert_eq!(mul(-1, 128), -1);
    assert_eq!(mul(1, -128), -1);
    assert_eq!(mul(-1, -128), 1);
    assert_eq!(mul(3, 128), 2);
    assert_eq!(mul(-3, 128), -2);
    assert_eq!(mul(1, 383), 1);
    assert_eq!(mul(1, 384), 2);
}

#[test]
fn mul_saturates_at_the_i32_bounds() {
    assert_eq!(mul(i32::MAX, ONE), i32::MAX);
    assert_eq!(mul(i32::MIN, ONE), i32::MIN);
    assert_eq!(mul(i32::MAX, fx(2)), i32::MAX);
    assert_eq!(mul(i32::MIN, fx(2)), i32::MIN);
    assert_eq!(mul(i32::MAX, fx(-2)), i32::MIN);
    assert_eq!(mul(i32::MIN, -ONE), i32::MAX);
}

#[test]
fn div_divides_and_rounds() {
    assert_eq!(div(fx(6), fx(3)), fx(2));
    assert_eq!(div(ONE, fx(3)), 85);
    assert_eq!(div(fx(2), fx(3)), 171);
    assert_eq!(div(-fx(2), fx(3)), -171);
    assert_eq!(div(fx(2), -fx(3)), -171);
    assert_eq!(div(-fx(2), -fx(3)), 171);
}

#[test]
fn div_rounds_ties_away_from_zero() {
    assert_eq!(div(1, 512), 1);
    assert_eq!(div(-1, 512), -1);
    assert_eq!(div(1, -512), -1);
    assert_eq!(div(-1, -512), 1);
    assert_eq!(div(1, 513), 0);
    assert_eq!(div(3, 512), 2);
}

#[test]
fn div_by_zero_is_zero() {
    assert_eq!(div(fx(5), 0), 0);
    assert_eq!(div(-fx(5), 0), 0);
    assert_eq!(div(0, 0), 0);
}

#[test]
fn div_saturates_at_the_i32_bounds() {
    assert_eq!(div(i32::MAX, ONE), i32::MAX);
    assert_eq!(div(i32::MIN, ONE), i32::MIN);
    assert_eq!(div(i32::MAX, 1), i32::MAX);
    assert_eq!(div(i32::MIN, 1), i32::MIN);
    assert_eq!(div(i32::MIN, -ONE), i32::MAX);
}

#[test]
fn round_goes_half_away_from_zero() {
    assert_eq!(round(0), 0);
    assert_eq!(round(127), 0);
    assert_eq!(round(128), 1);
    assert_eq!(round(-127), 0);
    assert_eq!(round(-128), -1);
    assert_eq!(round(383), 1);
    assert_eq!(round(384), 2);
    assert_eq!(round(-384), -2);
    assert_eq!(round(fx(-7)), -7);
    assert_eq!(round(i32::MAX), 8_388_608);
    assert_eq!(round(i32::MIN), -8_388_608);
}

#[test]
fn floor_goes_down() {
    assert_eq!(floor(0), 0);
    assert_eq!(floor(255), 0);
    assert_eq!(floor(256), 1);
    assert_eq!(floor(-1), -1);
    assert_eq!(floor(-256), -1);
    assert_eq!(floor(-257), -2);
    assert_eq!(floor(i32::MAX), 8_388_607);
    assert_eq!(floor(i32::MIN), -8_388_608);
}

#[test]
fn ceil_goes_up() {
    assert_eq!(ceil(0), 0);
    assert_eq!(ceil(1), 1);
    assert_eq!(ceil(256), 1);
    assert_eq!(ceil(257), 2);
    assert_eq!(ceil(-1), 0);
    assert_eq!(ceil(-255), 0);
    assert_eq!(ceil(-256), -1);
    assert_eq!(ceil(-257), -1);
    assert_eq!(ceil(i32::MAX), 8_388_608);
    assert_eq!(ceil(i32::MIN), -8_388_608);
}

#[test]
fn sin_and_cos_hit_the_quarter_turns() {
    assert_eq!(sin(0), 0);
    assert_eq!(sin(402), ONE);
    assert_eq!(sin(804), 0);
    assert_eq!(sin(1206), -ONE);
    assert_eq!(sin(-402), -ONE);
    assert_eq!(cos(0), ONE);
    assert_eq!(cos(402), 0);
    assert_eq!(cos(804), -ONE);
    assert_eq!(cos(1206), 0);
    assert_eq!(cos(TAU), ONE);
}

#[test]
fn sin_is_odd_and_cos_is_even() {
    for a in (-5000..5000).step_by(7) {
        assert_eq!(sin(-a), -sin(a), "sin at {a}");
        assert_eq!(cos(-a), cos(a), "cos at {a}");
    }
}

#[test]
fn sin_and_cos_repeat_every_turn() {
    for k in 0..50 {
        let a = -3000 + k * 131;
        assert_eq!(sin(a + TAU), sin(a), "sin at {a}");
        assert_eq!(cos(a + TAU), cos(a), "cos at {a}");
        assert_eq!(sin(a - 5 * TAU), sin(a), "sin at {a} - 5 turns");
    }
}

#[test]
fn sin_and_cos_track_the_float_functions_of_the_turn() {
    // A turn is exactly TAU here. The table is interpolated between 1024 steps a turn,
    // far finer than 1/256, so only the final rounding to 1/256 is left.
    for a in -4000..4000 {
        let turn = f64::from(a) / f64::from(TAU) * std::f64::consts::TAU;
        assert!(
            (real(sin(a)) - turn.sin()).abs() <= 0.6 / 256.0,
            "sin at {a}"
        );
        assert!(
            (real(cos(a)) - turn.cos()).abs() <= 0.6 / 256.0,
            "cos at {a}"
        );
    }
}

#[test]
fn sin_and_cos_are_within_one_256th_of_radians_over_a_turn() {
    // TAU is 2 pi rounded down by half a 256th, which adds at most half a 256th by one turn.
    for a in -TAU..=TAU {
        assert!(
            (real(sin(a)) - real(a).sin()).abs() <= 1.0 / 256.0,
            "sin at {a}"
        );
        assert!(
            (real(cos(a)) - real(a).cos()).abs() <= 1.0 / 256.0,
            "cos at {a}"
        );
    }
}

#[test]
fn sin_survives_extreme_angles() {
    assert!(sin(i32::MAX).abs() <= ONE);
    assert!(sin(i32::MIN).abs() <= ONE);
    assert!(cos(i32::MAX).abs() <= ONE);
    assert!(cos(i32::MIN).abs() <= ONE);
}

#[test]
fn every_table_entry_is_within_one_65536th_of_sin() {
    for (i, &entry) in SIN_QUARTER.iter().enumerate() {
        let step = f64::from(u32::try_from(i).unwrap_or(0));
        let want = (step * std::f64::consts::PI / 512.0).sin() * 65536.0;
        assert!((f64::from(entry) - want).abs() <= 1.0, "entry {i}");
    }
}

#[test]
fn sqrt_is_exact_on_perfect_squares() {
    assert_eq!(sqrt(0), 0);
    assert_eq!(sqrt(ONE), ONE);
    assert_eq!(sqrt(fx(9)), fx(3));
    assert_eq!(sqrt(fx(10_000)), fx(100));
    assert_eq!(sqrt(64), HALF);
}

#[test]
fn sqrt_rounds_to_nearest() {
    assert_eq!(sqrt(1), 16);
    assert_eq!(sqrt(2), 23);
    assert_eq!(sqrt(255), 255);
    assert_eq!(sqrt(fx(2)), 362);
    assert_eq!(sqrt(i32::MAX), 741_455);
}

#[test]
fn sqrt_of_a_negative_is_zero() {
    assert_eq!(sqrt(-1), 0);
    assert_eq!(sqrt(-ONE), 0);
    assert_eq!(sqrt(i32::MIN), 0);
}

#[test]
fn hypot_is_exact_on_pythagorean_triples() {
    assert_eq!(hypot(fx(3), fx(4)), fx(5));
    assert_eq!(hypot(-fx(3), fx(4)), fx(5));
    assert_eq!(hypot(fx(3), -fx(4)), fx(5));
    assert_eq!(hypot(fx(5), fx(12)), fx(13));
    assert_eq!(hypot(0, 0), 0);
    assert_eq!(hypot(0, -fx(7)), fx(7));
}

#[test]
fn hypot_rounds_to_nearest_and_saturates() {
    assert_eq!(hypot(ONE, ONE), 362);
    assert_eq!(hypot(4, 2), 4);
    assert_eq!(hypot(2, 3), 4);
    assert_eq!(hypot(i32::MAX, 0), i32::MAX);
    assert_eq!(hypot(i32::MIN, i32::MIN), i32::MAX);
}

#[test]
fn pow_unit_keeps_the_ends() {
    for e in [1, 64, 141, 256, 384, 1000] {
        assert_eq!(pow_unit(ONE, e), ONE, "one to the {e}");
        assert_eq!(pow_unit(0, e), 0, "zero to the {e}");
    }
}

#[test]
fn pow_unit_is_within_two_256ths_of_the_float_power() {
    for e in [141, 384] {
        for x in [1, 16, 32, 64, 100, 128, 192, 230, 255] {
            let want = real(x).powf(real(e));
            let got = real(pow_unit(x, e));
            assert!(
                (got - want).abs() <= 2.0 / 256.0,
                "{x}^{e}: {got} vs {want}"
            );
        }
    }
}

#[test]
fn pow_unit_rounds_every_input_to_the_nearest_256th() {
    for e in [1, 64, 141, 256, 384, 512, 2560] {
        for x in 0..=ONE {
            let want = real(x).powf(real(e));
            let got = real(pow_unit(x, e));
            assert!(
                (got - want).abs() <= 0.6 / 256.0,
                "{x}^{e}: {got} vs {want}"
            );
        }
    }
}

#[test]
fn pow_unit_clamps_its_inputs() {
    assert_eq!(pow_unit(fx(2), 384), ONE);
    assert_eq!(pow_unit(-5, 141), 0);
    assert_eq!(pow_unit(HALF, 0), ONE);
    assert_eq!(pow_unit(HALF, -ONE), ONE);
    assert_eq!(pow_unit(HALF, ONE), HALF);
    assert_eq!(pow_unit(HALF, fx(2)), 64);
}

#[test]
fn secs_wraps_every_hour() {
    assert_eq!(secs(0), 0);
    assert_eq!(secs(500), HALF);
    assert_eq!(secs(1_000), ONE);
    assert_eq!(secs(3_599_999), 921_599);
    assert_eq!(secs(3_600_000), 0);
    assert_eq!(secs(3_601_000), ONE);
    assert_eq!(secs(u64::MAX), 397_213);
}

#[test]
fn clamp_u8_clamps_to_a_byte() {
    assert_eq!(clamp_u8(i32::MIN), 0);
    assert_eq!(clamp_u8(-1), 0);
    assert_eq!(clamp_u8(0), 0);
    assert_eq!(clamp_u8(1), 1);
    assert_eq!(clamp_u8(128), 128);
    assert_eq!(clamp_u8(255), 255);
    assert_eq!(clamp_u8(256), 255);
    assert_eq!(clamp_u8(i32::MAX), 255);
}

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
fn polygon_spans_of_too_few_points_is_empty() {
    assert_eq!(spans(&[]), []);
    assert_eq!(spans(&[(0, 0)]), []);
    assert_eq!(spans(&[(0, 0), (fx(4), fx(4))]), []);
    assert_eq!(spans(&[(0, 0), (fx(2), fx(2)), (fx(4), fx(4))]), []);
}
