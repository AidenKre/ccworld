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
        assert!((f64::from(entry) - want).abs() <= 0.5, "entry {i}");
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
fn sin_cos_and_sqrt_are_pinned() {
    // Frozen outputs (ADR 0003): art checksums depend on these exact values.
    assert_eq!(sin(100), 98);
    assert_eq!(cos(100), 237);
    assert_eq!(sin(1000), -177);
    assert_eq!(cos(1000), -185);
    assert_eq!(sin(-777), -27);
    assert_eq!(cos(-777), -255);
    assert_eq!(sin(123_456), -253);
    assert_eq!(cos(123_456), 42);
    assert_eq!(sqrt(3), 28);
    assert_eq!(sqrt(1000), 506);
    assert_eq!(sqrt(12_345), 1778);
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
fn pow_table_matches_pow_unit_for_every_input() {
    for e in [1, 141, 256, 282, 384, 2560] {
        let table = pow_table(e);
        for (x, &v) in (0..=ONE).zip(table.iter()) {
            assert_eq!(v, pow_unit(x, e), "{x}^{e}");
        }
    }
    assert_eq!(pow_table(384)[256], ONE);
    assert_eq!(pow_table(384)[0], 0);
}

#[test]
fn pow_unit_is_pinned() {
    // Frozen outputs (ADR 0003). These sit next to half-way cases, so they also pin the
    // rounding inside the Q32 loop.
    assert_eq!(pow_unit(4, 384), 0);
    assert_eq!(pow_unit(36, 384), 13);
    assert_eq!(pow_unit(100, 384), 62);
    assert_eq!(pow_unit(183, 474), 138);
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
fn secs_wraps_with_the_scene_clock() {
    assert_eq!(CLOCK_WRAP_MS, 54_672_000);
    assert_eq!(secs(0), 0);
    assert_eq!(secs(500), HALF);
    assert_eq!(secs(1_000), ONE);
    assert_eq!(secs(CLOCK_WRAP_MS - 1), 13_996_031);
    assert_eq!(secs(CLOCK_WRAP_MS), 0);
    assert_eq!(secs(CLOCK_WRAP_MS + 1_000), ONE);
    assert_eq!(secs(u64::MAX), 9_183_133);
}

#[test]
fn every_second_build_period_divides_the_wrap() {
    for period_ms in [
        400, 800, 2_000, 4_000, 8_000, 16_000, 272_000, 804_000, 1_608_000,
    ] {
        assert_eq!(CLOCK_WRAP_MS % period_ms, 0, "{period_ms} ms");
    }
    assert_ne!(CLOCK_WRAP_MS % 5_000, 0);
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
