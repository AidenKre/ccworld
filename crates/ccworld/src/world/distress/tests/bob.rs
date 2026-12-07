//! The fire rides the hull as it bobs; the glow on the water stays on the sea.

use super::*;

/// Two scene times a bob apart in the cycle whose hull rows differ, as `(time, bob)` pairs.
fn two_bobs(k: i32) -> [(Fx, i32); 2] {
    let all: Vec<(Fx, i32)> = (0..16)
        .map(|n| n * BOB_PERIOD / 16)
        .map(|t| (t, bob_row(BOB_RATE, k, PHASE, t)))
        .collect();
    let low = all.iter().min_by_key(|p| p.1).copied().unwrap_or_default();
    let high = all.iter().max_by_key(|p| p.1).copied().unwrap_or_default();
    [low, high]
}

/// The ship of `ship()` drawn at `t`, burning or not, and frozen into the ice or not; its box.
fn drawn_at(view: &View, burning: bool, frozen: bool, t: Fx) -> (Canvas, DrawnShip) {
    let mut s = ship(burning.then_some(OLD_MS));
    s.fx.frozen_ms = frozen.then_some(OLD_MS);
    let mut c = canvas(view, SEA);
    let boxes = paint_fleet(&mut c, view, &[s], t);
    (c, boxes[0])
}

/// The pixels the fire changed: where the burning ship differs from the calm one at `t`.
fn changed(view: &View, frozen: bool, t: Fx) -> (Vec<(i32, i32, Rgb)>, DrawnShip) {
    let (calm, b) = drawn_at(view, false, frozen, t);
    let (burning, _) = drawn_at(view, true, frozen, t);
    let diff = (0..view.h)
        .flat_map(|y| (0..view.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let p = burning.get(x, y)?;
            (calm.get(x, y)? != p).then_some((x, y, p))
        })
        .collect();
    (diff, b)
}

/// The lowest row of flame, and the lowest row of light on the water below the waterline `sea`.
fn feet_and_glow(diff: &[(i32, i32, Rgb)], sea: i32) -> (i32, i32) {
    let feet = diff
        .iter()
        .filter(|p| FLAME.contains(&p.2))
        .map(|p| p.1)
        .max();
    let glow = diff.iter().filter(|p| p.1 > sea).map(|p| p.1).max();
    (feet.unwrap_or(-1), glow.unwrap_or(-1))
}

#[test]
fn the_flames_ride_the_hull_and_the_glow_stays_on_the_sea() {
    for k in [1, 2] {
        let view = View::new(k);
        let [(t0, bob0), (t1, bob1)] = two_bobs(k);
        assert_ne!(bob0, bob1, "k={k}: the hull must move");
        let ((d0, b0), (d1, b1)) = (changed(&view, false, t0), changed(&view, false, t1));
        assert_eq!(b0.waterline, b1.waterline, "the box is the ship at rest");
        let sea = b0.waterline;
        let (feet0, glow0) = feet_and_glow(&d0, sea);
        let (feet1, glow1) = feet_and_glow(&d1, sea);
        let deck = sea - view.len(fx(7), 3);
        assert_eq!(feet0, deck + bob0, "k={k}");
        assert_eq!(feet1, deck + bob1, "k={k}");
        assert_eq!(feet1 - feet0, bob1 - bob0, "k={k}: as far as the hull");
        assert_eq!(glow0, sea + view.len(fx(8), 3) - 1, "k={k}");
        assert_eq!(glow1, glow0, "k={k}: the water glow does not rise and fall");
    }
}

#[test]
fn the_flames_of_a_ship_frozen_in_the_ice_stand_still() {
    for k in [1, 2] {
        let view = View::new(k);
        let [(t0, _), (t1, _)] = two_bobs(k);
        let (d0, b) = changed(&view, true, t0);
        let (d1, _) = changed(&view, true, t1);
        let deck = b.waterline - view.len(fx(7), 3);
        assert_eq!(feet_and_glow(&d0, b.waterline).0, deck, "k={k}");
        assert_eq!(feet_and_glow(&d1, b.waterline).0, deck, "k={k}");
    }
}

#[test]
fn the_whole_fire_but_the_glow_on_the_water_moves_with_the_hull() {
    for k in [1, 2] {
        let view = View::new(k);
        let sea = boxed().waterline;
        for (error_ms, ms) in [
            (1_500, 130),
            (5_000, 1_650),
            (5_000, 2_900),
            (60_000, 9_990),
        ] {
            let burn = |bob: i32| {
                let mut c = canvas(&view, BLACK);
                paint_fire(&mut c, &view, &boxed(), bob, 7, error_ms, at_ms(ms));
                c
            };
            let rest = burn(0);
            assert!(
                lit(&rest) > usize::try_from(100 * k).unwrap_or(0),
                "k={k} {error_ms} {ms}"
            );
            for bob in [-1, 1, 2] {
                let moved = burn(bob);
                assert_ne!(moved, rest, "k={k} bob={bob}");
                let at = |c: &Canvas, x: i32, y: i32| c.get(x, y).unwrap_or_default();
                for x in 0..view.w {
                    // Above the sea, every flame, firelight, puff and spark stands `bob`
                    // rows lower; none reaches the water.
                    for y in (0..=sea).filter(|y| (0..=sea).contains(&(y + bob))) {
                        assert_eq!(at(&moved, x, y + bob), at(&rest, x, y), "k={k} ({x},{y})");
                    }
                    for y in sea + 1..view.h {
                        assert_eq!(at(&moved, x, y), at(&rest, x, y), "k={k} water ({x},{y})");
                    }
                }
            }
        }
    }
}
