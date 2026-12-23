//! Tests of the islands of the open water: where they may lie, how sparse they are, and that
//! a view's islands stay put when the window grows.

use super::*;
use crate::world::fixed::{floor, hypot};
use crate::world::geo::{CX, CY, ISLE, ISLETS, LandMask, land_in, land_with};

/// The land with every island of the world shown.
fn land(x: Fx, y: Fx) -> Option<u8> {
    land_with(&mut Lookup::new(Shown::ALL), x, y)
}

/// Every island of a wide stretch of sea round the home island.
fn all() -> Vec<Isle> {
    (-30..30)
        .flat_map(|r| (-30..30).filter_map(move |c| isle(c, r)))
        .collect()
}

/// The islands `view` shows that reach into its picture.
fn shown(view: &View) -> Vec<Isle> {
    let (lo, hi) = (
        view.to_world(0, view.hz),
        view.to_world(view.w, view.bottom),
    );
    let inside = |i: &Isle| {
        let b = i.reach;
        b.cx + b.rx >= lo.0 && b.cx - b.rx <= hi.0 && b.cy - b.ry <= hi.1
    };
    around(Shown::of(view), lo, hi).filter(inside).collect()
}

/// The width of an island's ellipses, without the coast's wobble.
fn width(i: &Isle) -> Fx {
    let left = i.lobes().iter().map(|e| e.cx - e.rx).min().unwrap_or(0);
    let right = i.lobes().iter().map(|e| e.cx + e.rx).max().unwrap_or(0);
    right - left
}

/// The water between the boxes of two islands' coasts.
fn water(a: &Isle, b: &Isle) -> Fx {
    let (a, b) = (a.reach, b.reach);
    let dx = ((a.cx - b.cx).abs() - a.rx - b.rx).max(0);
    let dy = ((a.cy - b.cy).abs() - a.ry - b.ry).max(0);
    hypot(dx, dy)
}

#[test]
fn a_cell_gives_the_same_island_every_time() {
    let some: Vec<_> = (-5..5).map(|c| isle(c, -3)).collect();
    assert_eq!(some, (-5..5).map(|c| isle(c, -3)).collect::<Vec<_>>());
    assert!(some.iter().any(Option::is_some));
    assert!(some.windows(2).any(|w| w[0] != w[1]));
}

#[test]
fn no_island_reaches_into_the_sea_of_the_136_by_40_view() {
    let small = View::new(1);
    let (left, top) = small.to_world(0, small.hz);
    let (right, bottom) = small.to_world(small.w, small.bottom);
    for i in all() {
        let b = i.reach;
        let apart =
            b.cx + b.rx < left || b.cx - b.rx > right || b.cy + b.ry < top || b.cy - b.ry > bottom;
        assert!(apart, "{:?}", (b.cx / 256, b.cy / 256));
    }
    assert_eq!(shown(&small), []);
}

/// Whether two views of the same world both reach the island's box.
fn reaches(view: &View, i: &Isle) -> bool {
    let (lo, hi) = (
        view.to_world(0, view.hz),
        view.to_world(view.w, view.bottom),
    );
    let b = i.reach;
    b.cx + b.rx >= lo.0 && b.cx - b.rx <= hi.0 && b.cy - b.ry <= hi.1 && b.cy + b.ry >= lo.1
}

#[test]
fn an_island_one_view_shows_and_a_bigger_one_does_not_is_in_a_ships_way() {
    let sizes = [
        (204, 60),
        (272, 80),
        (300, 90),
        (340, 100),
        (408, 120),
        (480, 140),
        (540, 160),
        (600, 180),
        (680, 200),
    ];
    let (mut kept, mut dropped) = (0, 0);
    for (n, &(cols, rows)) in sizes.iter().enumerate() {
        let small = View::sized(cols, rows);
        let before = shown(&small);
        assert_eq!(before, shown(&small));
        for &(c, r) in &sizes[n + 1..] {
            let big = View::sized(c, r);
            let now = shown(&big);
            for i in &before {
                if now.contains(i) {
                    kept += 1;
                    continue;
                }
                // Without the slots the bigger view would show it: its horizon is higher.
                let slots = fishing_slots(&big);
                let near = slots.iter().any(|s| {
                    let dx = ((s.x - i.reach.cx).abs() - i.reach.rx).max(0);
                    let dy = ((s.y - i.reach.cy).abs() - i.reach.ry).max(0);
                    dx < fx(17 + 70) && dy < fx(56)
                });
                assert!(near, "{c}x{r} lost an island of {cols}x{rows} for nothing");
                dropped += 1;
            }
        }
    }
    assert!(kept > 20 && dropped > 0, "{kept} kept, {dropped} dropped");
}

#[test]
fn a_window_that_grows_shows_more_islands() {
    for (cols, rows, range) in [(272, 80, 7..=9), (408, 120, 20..=26), (680, 200, 65..=85)] {
        let view = View::sized(cols, rows);
        let count = shown(&view).iter().filter(|i| reaches(&view, i)).count();
        assert!(range.contains(&count), "{cols}x{rows}: {count}");
    }
}

/// How many islands are centred in each square of 600 units of a wide stretch of sea.
fn per_square() -> Vec<usize> {
    let mut squares = std::collections::BTreeMap::new();
    for gx in -8..8 {
        for gy in -8..8 {
            squares.insert((gx, gy), 0);
        }
    }
    for i in all() {
        let at = (
            floor(i.reach.cx).div_euclid(600),
            floor(i.reach.cy).div_euclid(600),
        );
        if let Some(n) = squares.get_mut(&at) {
            *n += 1;
        }
    }
    squares.into_values().collect()
}

#[test]
fn islands_gather_in_groups_with_wide_empty_water_between() {
    let squares = per_square();
    let empty = squares.iter().filter(|&&n| n <= 1).count();
    let busy = squares.iter().filter(|&&n| n >= 5).count();
    assert!(empty * 8 > squares.len(), "{empty} of {}", squares.len());
    assert!(busy * 8 > squares.len(), "{busy} of {}", squares.len());
}

#[test]
fn islands_keep_sixty_units_of_water_between_their_coasts() {
    let all = all();
    for (n, a) in all.iter().enumerate() {
        for b in &all[n + 1..] {
            assert!(water(a, b) >= fx(60), "{a:?} {b:?}");
        }
        for e in &ISLETS {
            let islet = Isle { reach: *e, ..*a };
            assert!(water(a, &islet) >= fx(30), "{a:?} by {e:?}");
        }
    }
}

/// How many islands lie for each million units of water, among those centred between `from`
/// and `to` units from the harbour's middle, one across counting for 5/9 of one down.
fn per_million(from: i64, to: i64) -> i64 {
    let far = |x: i64, y: i64| {
        let (across, down) = (x * 5 / 9, y);
        (across * across + down * down).isqrt()
    };
    let ring = |x: i64, y: i64| (from..to).contains(&far(x, y));
    let at = |v: Fx, c: Fx| i64::from(floor(v - c));
    let islands = all()
        .iter()
        .filter(|i| ring(at(i.reach.cx, CX), at(i.reach.cy, CY)))
        .count();
    // The ring's water, counted in squares of 20 units.
    let squares = (-400_i64..400)
        .flat_map(|x| (-200_i64..200).map(move |y| (x * 20 + 10, y * 20 + 10)))
        .filter(|&(x, y)| ring(x, y))
        .count();
    i64::try_from(islands).unwrap_or(0) * 1_000_000 / i64::try_from(squares * 400).unwrap_or(1)
}

#[test]
fn islands_thicken_away_from_the_harbour_and_stay_sparser_than_the_islets() {
    let (near, middle, far) = (
        per_million(0, 400),
        per_million(400, 800),
        per_million(800, 1600),
    );
    assert!(near < middle && middle < far, "{near} {middle} {far}");
    assert!(near * 4 < far * 3, "{near} {middle} {far}");
    // The islets lie about one to 25 000 units of their 500 by 200: 40 to the million.
    assert!(far < 40, "{near} {middle} {far}");
}

#[test]
fn a_crowded_island_gives_way_to_its_neighbour_of_higher_rank() {
    let (mut crowded_out, mut big_drawn, mut big_stands) = (0, 0, 0);
    for r in -12..12 {
        for c in -12..12 {
            let Some(first) = drawn(c, r) else {
                assert_eq!(isle(c, r), None);
                continue;
            };
            big_drawn += u32::from(first.big);
            match isle(c, r) {
                Some(stands) => {
                    assert_eq!(stands, first);
                    big_stands += u32::from(first.big);
                }
                None => crowded_out += 1,
            }
        }
    }
    assert!(crowded_out > 20, "{crowded_out}");
    // Big ones outrank small ones, so few of them are lost.
    assert!(
        big_stands * 10 > big_drawn * 8,
        "{big_stands} of {big_drawn}"
    );
}

#[test]
fn about_one_island_in_six_is_at_least_twice_as_wide_as_an_islet() {
    let widest = ISLETS.iter().map(|e| 2 * e.rx).max().unwrap_or(0);
    let all = all();
    let (big, small): (Vec<_>, Vec<_>) = all.iter().partition(|i| i.big);
    let share = big.len() * 600 / all.len();
    assert!((75..130).contains(&share), "{share} in 600");
    assert!(
        big.iter()
            .all(|i| width(i) >= 2 * widest && i.ridge().is_some())
    );
    assert!(
        small
            .iter()
            .all(|i| width(i) < 2 * widest && i.ridge().is_none())
    );
    assert!(big.iter().any(|i| i.lobes().len() == 2));
    assert!(big.iter().any(|i| i.lobes().len() == 3));
    assert!(small.iter().any(|i| i.lobes().len() == 1));
    assert!(small.iter().any(|i| i.lobes().len() == 2));
}

#[test]
fn a_coast_stays_in_the_box_of_its_island() {
    for i in all().iter().step_by(97) {
        let b = i.reach;
        let mut land_points = 0;
        for x in floor(b.cx - b.rx) - 30..floor(b.cx + b.rx) + 30 {
            for y in floor(b.cy - b.ry) - 30..floor(b.cy + b.ry) + 30 {
                let (x, y) = (fx(x), fx(y));
                if land(x, y).is_none() {
                    continue;
                }
                assert_eq!(land(x, y), Some(ISLE));
                assert!((x - b.cx).abs() <= b.rx && (y - b.cy).abs() <= b.ry);
                land_points += 1;
            }
        }
        assert!(land_points > 100, "{land_points}");
    }
}

#[test]
fn pines_stand_on_their_island_and_a_big_one_has_a_wood() {
    for i in all().iter().step_by(11) {
        let pines: Vec<_> = i.pines().collect();
        assert_eq!(pines, i.pines().collect::<Vec<_>>());
        let range = if i.big { 6..=12 } else { 0..=3 };
        assert!(range.contains(&pines.len()), "{}", pines.len());
        for (x, y) in pines {
            assert_eq!(land(x, y), Some(ISLE), "{i:?}");
        }
    }
}

#[test]
fn an_island_the_horizon_would_cut_is_left_out() {
    let shows = |view: &View, i: &Isle| Shown::of(view).shows(i);
    let view = View::sized(272, 80);
    let top = sea_top(&view);
    let cut = all()
        .into_iter()
        .find(|i| {
            let b = i.reach;
            b.cy - b.ry < top
                && b.cy + b.ry > top + fx(8)
                && land(b.cx, b.cy).is_some()
                && shows(&View::sized(408, 120), i)
        })
        .expect("one straddles the horizon of 272 x 80");
    let b = cut.reach;
    assert_eq!(land(b.cx, b.cy), Some(ISLE));
    assert_eq!(land_in(&view, b.cx, b.cy), None);
    assert_eq!(land_in(&View::sized(408, 120), b.cx, b.cy), Some(ISLE));
    assert!(!shows(&view, &cut));
    assert!(Shown::ALL.shows(&cut) && !Shown::NONE.shows(&cut));
}

#[test]
fn a_view_keeps_the_answer_it_gave_until_another_is_asked() {
    let (a, b) = (View::sized(272, 80), View::sized(408, 120));
    let first = Shown::of(&a);
    assert_eq!(Shown::of(&a), first);
    assert_ne!(Shown::of(&b), first);
    assert_eq!(Shown::of(&a), first);
}

#[test]
fn the_mask_holds_the_islands_and_the_rock_of_the_big_ones() {
    let view = View::sized(408, 120);
    let mask = LandMask::new(&view);
    let (mut isle_px, mut rock) = (0, 0);
    let mut lookup = Lookup::new(Shown::of(&view));
    for y in view.hz + 1..=view.bottom {
        for x in 0..view.w {
            let (wx, wy) = view.to_world(x, y);
            assert_eq!(mask.landmass(x, y), land_in(&view, wx, wy), "{x} {y}");
            if mask.landmass(x, y) == Some(ISLE) {
                isle_px += 1;
                if mask.is_crag(x, y) {
                    rock += 1;
                    assert!(lookup.at(wx, wy).is_some_and(|i| i.big));
                }
            }
        }
    }
    assert!(isle_px > 1000, "{isle_px}");
    assert!(rock > 50 && rock * 3 < isle_px, "{rock} of {isle_px}");
}

#[test]
fn a_lookup_answers_as_the_cells_do_whatever_it_was_asked_before() {
    let mut lookup = Lookup::new(Shown::ALL);
    for (x, y) in [
        (900, -500),
        (905, -500),
        (-900, -500),
        (900, 500),
        (900, -500),
    ] {
        let (x, y) = (fx(x), fx(y));
        let fresh = Lookup::new(Shown::ALL).at(x, y).copied();
        assert_eq!(lookup.at(x, y).copied(), fresh);
    }
}
