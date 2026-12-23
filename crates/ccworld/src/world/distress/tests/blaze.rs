//! Tests for a fire in its three parts, which a ship shown as pictures has drawn apart.

use super::super::{Blaze, fire_age, fire_step};
use super::*;

/// Scene time `ms` milliseconds in.
fn at(ms: i32) -> Fx {
    (ms * 256 + 999) / 1000
}

#[test]
fn the_three_parts_of_a_blaze_are_the_fire_drawn_whole() {
    let view = View::new(1);
    for (bob, ms, t) in [(0, 60_000, 0), (1, 1_500, at(300)), (-1, OLD_MS, at(2_700))] {
        for ground in [SEA, BLACK, WHITE] {
            let mut whole = canvas(&view, ground);
            paint_fire(&mut whole, &view, &boxed(), bob, 9, ms, t);
            let mut parts = canvas(&view, ground);
            let blaze = Blaze::of(&view, &boxed(), bob, 9, (ms, t)).unwrap();
            blaze.on_water(&mut parts, &view);
            blaze.light(&mut parts, &view);
            blaze.flames(&mut parts, &view);
            assert_eq!(whole.pixels(), parts.pixels(), "{bob} {ms} {t}");
            assert_ne!(whole.pixels(), canvas(&view, ground).pixels());
        }
    }
}

/// The rows of the pixels one part of the fire of `boxed()` changes on a dark sea.
fn rows_of(part: impl Fn(&Blaze, &mut Canvas, &View), bob: i32) -> (i32, i32, usize) {
    let view = View::new(1);
    let mut c = canvas(&view, SEA);
    let blaze = Blaze::of(&view, &boxed(), bob, 9, (60_000, 0)).unwrap();
    part(&blaze, &mut c, &view);
    let rows: Vec<i32> = (0..view.h)
        .filter(|&y| (0..view.w).any(|x| c.get(x, y) != Some(SEA)))
        .collect();
    (rows[0], rows[rows.len() - 1], rows.len())
}

#[test]
fn the_glow_lies_on_the_water_at_rest_and_the_rest_rides_with_the_hull() {
    let water = rows_of(Blaze::on_water, 0);
    assert!(
        water.0 >= 150,
        "at the waterline of row 150 and under it: {water:?}"
    );
    assert_eq!(rows_of(Blaze::on_water, 1), water, "the water does not bob");
    let light = rows_of(Blaze::light, 0);
    assert!(light.0 > 100 && light.1 < 157, "round the deck: {light:?}");
    let flames = rows_of(Blaze::flames, 0);
    assert!(flames.1 < 150, "over the water: {flames:?}");
    assert!(flames.0 < 123, "well over the deck in row 143: {flames:?}");
    for part in [Blaze::light, Blaze::flames] {
        let (top, bottom, count) = rows_of(part, 0);
        assert_eq!(rows_of(part, 1), (top + 1, bottom + 1, count));
    }
}

#[test]
fn there_is_no_blaze_before_the_fire_catches() {
    let view = View::new(1);
    assert!(Blaze::of(&view, &boxed(), 0, 9, (FIRE_FROM_MS - 1, 0)).is_none());
    assert!(Blaze::of(&view, &boxed(), 0, 9, (FIRE_FROM_MS, 0)).is_some());
}

#[test]
fn a_fire_has_an_age_while_it_grows_and_one_age_once_grown() {
    assert_eq!(fire_age(0), None);
    assert_eq!(fire_age(FIRE_FROM_MS - 1), None);
    assert_eq!(fire_age(FIRE_FROM_MS), Some(FIRE_FROM_MS));
    assert_eq!(fire_age(1_500), Some(1_500));
    let grown = FIRE_FROM_MS + CATCH_MS;
    assert_eq!(fire_age(grown - 1), Some(grown - 1));
    assert_eq!(fire_age(grown), Some(grown));
    assert_eq!(fire_age(grown + 1), Some(grown));
    assert_eq!(fire_age(OLD_MS), Some(grown));
    // The same age is the same fire: a grown one is drawn alike a minute and an hour in.
    let view = View::new(1);
    let drawn = |ms: u64| {
        let mut c = canvas(&view, SEA);
        paint_fire(&mut c, &view, &boxed(), 0, 9, ms, 0);
        c
    };
    assert_eq!(drawn(60_000).pixels(), drawn(3_600_000).pixels());
    assert_eq!(drawn(grown).pixels(), drawn(60_000).pixels());
    assert_ne!(drawn(grown - 400).pixels(), drawn(grown).pixels());
}

#[test]
fn a_fire_goes_through_its_steps_five_a_second_and_round_in_four_seconds() {
    assert_eq!(fire_step(0), 0);
    let steps: Vec<usize> = (0..=20).map(|n| fire_step(at(n * 200))).collect();
    let want: Vec<usize> = (0..20).chain([0]).collect();
    assert_eq!(steps, want);
    // To the nearest step: a tick a millisecond early is in the step it is due in.
    // Time is in 1/256 s: 25 of them are 97 ms and 26 are 101, 998 are 3,898 and 999 3,902.
    assert_eq!(fire_step(25), 0);
    assert_eq!(fire_step(26), 1);
    assert_eq!(fire_step(998), 19);
    assert_eq!(fire_step(999), 0);
    assert_eq!(STEPS * STEP_MS, 4_000);
    // The step is all that scene time changes in a grown fire.
    let view = View::new(1);
    let drawn = |t: Fx| {
        let mut c = canvas(&view, SEA);
        paint_fire(&mut c, &view, &boxed(), 0, 9, 60_000, t);
        c
    };
    assert_eq!(drawn(at(600)).pixels(), drawn(at(4_600)).pixels());
    assert_ne!(drawn(at(600)).pixels(), drawn(at(800)).pixels());
}
