//! Tests that a planned wind answers as one that asks every slot, and that it does leave
//! slots out.

use super::*;

/// Pictures in pixels: smaller than the parts, a small window's and a very wide one's.
const SIZES: [(i64, i64); 5] = [(1, 1), (2, 3), (7, 1), (272, 156), (1360, 796)];

/// Places along an axis of `pixels` cut into `parts`: both sides of every edge, those
/// outside the picture among them, and a stride through it.
fn along(pixels: i64, parts: usize) -> Vec<i64> {
    let parts = i64::try_from(parts).unwrap();
    let length = pixels * ONE;
    let edges = (0..=parts).flat_map(|k| {
        let edge = k * length / parts;
        [edge - 1, edge, edge + 1]
    });
    edges
        .chain((0..9).map(|s| length * s / 9 + 12_345))
        .collect()
}

/// The places just inside the sides of every gust blowing at `t_ms`, where a slot left out
/// wrongly would show.
fn rims(wind: &mut Wind, t_ms: i64) -> Vec<(i64, i64)> {
    let mut rims = Vec::new();
    for i in 0..SLOTS {
        let slot = wind.slots[i];
        let turn = (t_ms + slot.phase_ms).div_euclid(slot.turn_ms);
        let age = t_ms - (turn * slot.turn_ms - slot.phase_ms);
        if turn < 0 || age >= slot.life_ms {
            continue;
        }
        let g = *wind.kept(i, turn);
        let (cx, cy) = (g.across(age, slot.life_ms), g.centre.1);
        let (rx, ry) = (3 * g.radius.0 - 1, 3 * g.radius.1 - 1);
        rims.extend([(cx - rx, cy), (cx + rx, cy), (cx, cy - ry), (cx, cy + ry)]);
    }
    rims
}

#[test]
fn a_planned_wind_answers_as_one_that_asks_every_slot() {
    for (wide, high) in SIZES {
        let mut planned = Wind::new(wide, high);
        let mut every = Wind::new(wide, high);
        let ys = along(high, DOWN);
        let places: Vec<(i64, i64)> = along(wide, ACROSS)
            .into_iter()
            .flat_map(|x| ys.iter().map(move |&y| (x, y)))
            .collect();
        let mut held_something = 0;
        for now in [-(1 << 40), -4_000, 0, 60_000, 1 << 39, (1 << 40) - 100] {
            planned.plan(now);
            for offset in [-3001, -3000, -2999, -1500, 0, 1500, 2999, 3000, 3001] {
                let t = now + offset;
                for (x, y) in places.iter().copied().chain(rims(&mut every, t)) {
                    assert_eq!(
                        planned.held(x, y, t),
                        every.held(x, y, t),
                        "{wide}x{high} now {now} t {t} x {x} y {y}"
                    );
                    let asked = planned.reach.slots(x, y, t);
                    for slot in 0..SLOTS {
                        let held = every.held_by(slot, x, y, t);
                        held_something += usize::from(held != 0);
                        assert!(
                            held == 0 || asked & (1 << slot) != 0,
                            "slot {slot} {wide}x{high} now {now} t {t} x {x} y {y}"
                        );
                    }
                }
            }
        }
        assert!(held_something > 1000, "{wide}x{high}: {held_something}");
    }
}

#[test]
fn a_planned_wind_agrees_at_every_instant_of_many_turns() {
    let mut planned = Wind::new(272, 156);
    let mut every = Wind::new(272, 156);
    for step in 0..600 {
        let now = step * 137;
        planned.plan(now);
        for t in [now - 2_100, now, now + 1_200] {
            for (x, y) in rims(&mut every, t) {
                assert_eq!(
                    planned.held(x, y, t),
                    every.held(x, y, t),
                    "t {t} x {x} y {y}"
                );
            }
        }
    }
}

#[test]
fn a_plan_leaves_out_most_slots_of_a_wide_picture() {
    let mut wind = Wind::new(1360, 796);
    let (mut asked, mut places) = (0_u32, 0_u32);
    for now in (0..40).map(|n| n * 1_731) {
        wind.plan(now);
        for x in 0..16 {
            for y in 0..8 {
                let (x, y) = (x * 85 * ONE, y * 99 * ONE);
                asked += wind.reach.slots(x, y, now).count_ones();
                places += 1;
            }
        }
    }
    let mean = f64::from(asked) / f64::from(places);
    assert!((1.0..8.0).contains(&mean), "{mean}");
}

#[test]
fn every_slot_is_asked_for_an_instant_or_a_place_a_plan_does_not_cover() {
    let (w, rows) = (1360 * ONE, 796 * ONE);
    let mut wind = Wind::new(1360, 796);
    assert_eq!(wind.reach.slots(0, 0, 0), ALL);
    wind.plan(60_000);
    for t in [57_000, 63_000] {
        assert_ne!(wind.reach.slots(0, 0, t), ALL, "t {t}");
        assert_ne!(wind.reach.slots(w - 1, rows - 1, t), ALL, "t {t}");
    }
    for t in [56_999, 63_001, i64::MIN, i64::MAX] {
        assert_eq!(wind.reach.slots(0, 0, t), ALL, "t {t}");
    }
    for (x, y) in [(-1, 0), (0, -1), (w, 0), (0, rows)] {
        assert_eq!(wind.reach.slots(x, y, 60_000), ALL, "x {x} y {y}");
    }
    assert_eq!(wind.reach.slots(i64::MIN, 0, 60_000), ALL);
    assert_eq!(wind.reach.slots(0, i64::MAX, 60_000), ALL);
    // A plan that cannot be made leaves none of the one before.
    for now in [i64::MIN, -FAR_MS - 1, FAR_MS + 1, i64::MAX] {
        wind.plan(60_000);
        wind.plan(now);
        assert!(!wind.planned_for(60_000), "now {now}");
        assert_eq!(wind.reach.slots(0, 0, 60_000), ALL, "now {now}");
    }
    for (w, rows) in [(0, 796), (1360, 0), (-1, 796), (1360, -1)] {
        let mut none = Wind::new(w, rows);
        none.plan(60_000);
        assert_eq!(none.reach.slots(0, 0, 60_000), ALL, "{w}x{rows}");
    }
}

#[test]
fn a_range_touches_the_parts_that_hold_any_of_it() {
    assert_eq!(touched(0, 9, 10, 4), 0b0001);
    assert_eq!(touched(9, 10, 10, 4), 0b0011);
    assert_eq!(touched(10, 10, 10, 4), 0b0010);
    assert_eq!(touched(-100, -1, 10, 4), 0);
    assert_eq!(touched(-100, 0, 10, 4), 0b0001);
    assert_eq!(touched(39, 90, 10, 4), 0b1000);
    assert_eq!(touched(40, 90, 10, 4), 0);
    assert_eq!(touched(-5, 45, 10, 4), 0b1111);
}
