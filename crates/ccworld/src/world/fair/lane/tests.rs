//! Tests of the shapes of a way: where it begins and ends, that it never leaves what is clear,
//! and that there is none where there cannot be one.

use super::*;

/// Checks that `way` goes from `from` to `to` a step to a neighbour each, all `clear`.
fn whole(from: Spot, to: Spot, way: &[Spot], clear: &impl Fn(Spot) -> bool) {
    let mut at = from;
    for &on in way {
        let step = (on.0 - at.0).abs().max((on.1 - at.1).abs());
        assert_eq!(step, 1, "{at:?} to {on:?}");
        assert!(clear(on), "{on:?}");
        at = on;
    }
    assert_eq!(at, to);
}

const LEVEL: (Fx, Fx) = (256, 0);
const HALT: (Fx, Fx) = (0, 0);

#[test]
fn a_length_of_one_keeps_the_way_it_points() {
    assert_eq!(unit((7, 0)), (256, 0));
    assert_eq!(unit((0, -3)), (0, -256));
    assert_eq!(unit((3, 4)), (154, 205));
    assert_eq!(unit((0, 0)), (0, 0));
}

#[test]
fn a_curve_with_nothing_in_the_way_goes_straight() {
    let way = curve(((0, 0), LEVEL), ((60, 0), LEVEL), &|_| true).unwrap();
    let straight: Vec<Spot> = (1..=60).map(|x| (x, 0)).collect();
    assert_eq!(way, straight);
}

#[test]
fn a_curve_leaves_and_arrives_the_way_it_is_told() {
    let way = curve(((0, 0), LEVEL), ((80, 40), LEVEL), &|_| true).unwrap();
    whole((0, 0), (80, 40), &way, &|_| true);
    assert!(way[..8].iter().all(|p| p.1 <= 1), "{way:?}");
    assert!(way[way.len() - 8..].iter().all(|p| p.1 >= 39), "{way:?}");
    // The same on both sides of its middle.
    let middle = way.iter().find(|p| p.0 == 40).unwrap();
    assert!((19..=21).contains(&middle.1));
}

#[test]
fn a_halt_is_left_and_reached_level_or_from_below() {
    let up = curve(((0, 60), HALT), ((60, 0), HALT), &|_| true).unwrap();
    whole((0, 60), (60, 0), &up, &|_| true);
    assert!(up[..6].iter().all(|p| p.1 >= 59), "{up:?}");
    let down = curve(((0, 0), HALT), ((60, 60), HALT), &|_| true).unwrap();
    assert!(down[down.len() - 6..].iter().all(|p| p.1 >= 59), "{down:?}");
}

#[test]
fn a_curve_swings_past_what_is_in_the_way_on_the_free_side() {
    let past = |rows: std::ops::RangeInclusive<i32>| {
        let clear = move |p: Spot| !((50..=60).contains(&p.0) && rows.contains(&p.1));
        let way = curve(((0, 0), LEVEL), ((110, 0), LEVEL), &clear).unwrap();
        whole((0, 0), (110, 0), &way, &clear);
        way.iter().find(|p| p.0 == 55).unwrap().1
    };
    assert!(past(-5..=60) < -5);
    assert!(past(-60..=5) > 5);
    let wall = |p: Spot| p.0 != 55;
    assert_eq!(curve(((0, 0), LEVEL), ((110, 0), LEVEL), &wall), None);
}

#[test]
fn a_way_round_goes_through_the_only_gap() {
    // A wall with a gap far below, which no curve reaches.
    let clear = |p: Spot| p.0 < 40 || p.0 > 60 || (70..=80).contains(&p.1);
    let (from, to) = ((1, 3), (98, 2));
    assert_eq!(curve((from, HALT), (to, HALT), &clear), None);
    let way = Field::new(&clear).detour(from, to).unwrap();
    whole(from, to, &way, &clear);
    // Not much longer than the two sides and the gap.
    assert!((130..190).contains(&way.len()), "{}", way.len());
    let shut = |p: Spot| p.0 != 50 && p.0 != 49;
    assert_eq!(Field::new(&shut).detour(from, to), None);
}

#[test]
fn a_way_round_reaches_no_farther_than_it_may() {
    let gap = |y: i32| move |p: Spot| p.0 < 40 || p.0 > 60 || (y..=y + 8).contains(&p.1);
    assert!(Field::new(&gap(80)).detour((0, 0), (100, 0)).is_some());
    assert_eq!(Field::new(&gap(96)).detour((0, 0), (100, 0)), None);
}

#[test]
fn a_way_round_has_its_corners_cut_off() {
    let clear = |p: Spot| p.0 < 40 || p.0 > 60 || p.1 >= 30;
    let way = Field::new(&clear).detour((0, 0), (100, 0)).unwrap();
    whole((0, 0), (100, 0), &way, &clear);
    // How sharply it turns within ten steps, as the sine and the cosine of the angle.
    for part in way.windows(21) {
        let (a, b, c) = (part[0], part[10], part[20]);
        let (ab, bc) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
        assert!(ab.0 * bc.0 + ab.1 * bc.1 > 0, "{a:?} {b:?} {c:?}");
    }
}
