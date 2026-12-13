//! Tests of the wind: its tables against floating point, and what the gusts hold.

use super::*;

/// `v` in fixed point as a float.
fn real(v: i64) -> f64 {
    v as f64 / ONE as f64
}

#[test]
fn the_bell_is_exp_of_minus_u_and_nothing_past_three_radii() {
    for step in 0..900 {
        let u = step * ONE / 100;
        let want = (-real(u)).exp();
        assert!((real(bell(u)) - want).abs() < 0.001, "u {step}/100");
    }
    assert_eq!(bell(0), ONE);
    assert_eq!(bell(-5), ONE);
    assert_eq!(bell(9 * ONE), 0);
    assert!(bell(9 * ONE - 1) > 0);
}

#[test]
fn the_swell_is_sine_squared_from_stir_to_gone() {
    for step in 0..=1000 {
        let p = step * ONE / 1000;
        let want = (std::f64::consts::PI * real(p)).sin().powi(2);
        assert!((real(swell(p)) - want).abs() < 0.001, "p {step}/1000");
    }
    assert_eq!((swell(0), swell(ONE / 2), swell(ONE)), (0, ONE, 0));
    assert_eq!((swell(-1), swell(ONE + 1)), (0, 0));
}

#[test]
fn draws_repeat_stay_under_one_and_differ() {
    assert_eq!(draw(7, 3), draw(7, 3));
    assert_ne!(draw(7, 3), draw(8, 3));
    assert_ne!(draw(7, 3), draw(7, 2));
    assert!((0..1000).all(|i| (0..ONE).contains(&draw(i, 1))));
    assert_eq!(milli(1500), ONE + ONE / 2);
    assert_eq!(times(milli(2000), milli(3000)), 6 * ONE);
}

#[test]
fn the_eddies_hold_both_ways_by_a_few_pixels() {
    let mut wind = Wind::new(272, 156);
    let (mut least, mut most, mut moved) = (0, 0, 0);
    for t in 0..200 {
        for x in 0..17 {
            let held = wind.held(x * 16 * ONE, 80 * ONE, t * 300);
            least = least.min(held);
            most = most.max(held);
            moved += i32::from(held.abs() > ONE / 2);
        }
    }
    assert!((-14 * ONE..-2 * ONE).contains(&least), "{}", real(least));
    assert!((2 * ONE..14 * ONE).contains(&most), "{}", real(most));
    assert!((300..3000).contains(&moved), "{moved}");
}

#[test]
fn an_answer_does_not_depend_on_what_was_asked_before() {
    let mut worn = Wind::new(272, 156);
    for t in [0, 90_000, 12_345, 1 << 39, 12_000, -4_000] {
        for x in [0, 100 * ONE, 271 * ONE] {
            let fresh = Wind::new(272, 156).held(x, 40 * ONE, t);
            assert_eq!(worn.held(x, 40 * ONE, t), fresh, "t {t} x {x}");
        }
    }
}

#[test]
fn a_big_gust_blows_for_ten_seconds_of_every_twelve_turn_about() {
    let at = |t| BigGusts::at(272, 156, t);
    let strongest = |t: i64| {
        let g = at(t);
        let pushes = g.blowing.map(|b| b.2);
        if pushes[0].abs() > pushes[1].abs() {
            pushes[0]
        } else {
            pushes[1]
        }
    };
    assert_eq!(strongest(0), 0);
    let first: Vec<i64> = (0..12).map(|s| strongest(s * 1000 + 500)).collect();
    let second: Vec<i64> = (12..24).map(|s| strongest(s * 1000 + 500)).collect();
    assert!(first.iter().all(|&p| p >= 0), "{first:?}");
    assert!(first.iter().any(|&p| p > 20 * ONE), "{first:?}");
    assert!(second.iter().any(|&p| p < -20 * ONE), "{second:?}");
    let still = (0..120).filter(|s| strongest(s * 1000) == 0).count();
    assert!((10..45).contains(&still), "{still}");
}

#[test]
fn a_big_gust_holds_most_at_its_centre() {
    let g = BigGusts::at(272, 156, 7_000);
    let (cx, cy, push) = g.blowing[1];
    assert!(push > 0);
    assert!((g.held(cx, cy) - push).abs() <= 1);
    let aside = g.held(cx + 92 * ONE, cy);
    assert!((aside - times(push, bell(ONE))).abs() <= 2);
    let below = g.held(cx, cy + times(92 * ONE, milli(700)));
    assert!((below - times(push, bell(ONE))).abs() <= 64);
    assert_eq!(g.held(cx + 400 * ONE, cy), 0);
    assert_eq!(BigGusts::default().held(cx, cy), 0);
}

#[test]
fn an_answer_holds_across_every_turn_of_every_slot_asked_back_and_forth() {
    let mut worn = Wind::new(272, 156);
    let edges: Vec<i64> = worn
        .slots
        .iter()
        .flat_map(|s| (0..4).map(move |n| n * s.turn_ms - s.phase_ms + 64 * s.turn_ms))
        .collect();
    let mut asks: Vec<i64> = edges
        .iter()
        .flat_map(|&e| [e - 1, e, e + 1])
        .chain((0..300).map(|n| n * 373))
        .collect();
    asks.sort_unstable();
    let backwards: Vec<i64> = asks.iter().rev().copied().collect();
    for t in asks.into_iter().chain(backwards) {
        for (x, y) in [(60 * ONE, 40 * ONE), (200 * ONE, 100 * ONE)] {
            let fresh = Wind::new(272, 156).held(x, y, t);
            assert_eq!(worn.held(x, y, t), fresh, "t {t}");
        }
    }
}
