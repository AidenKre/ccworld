//! The catch over time: how many pixels a heavy ship changes between frames, and that a fleet's
//! catch is painted ship by ship.

use std::collections::HashSet;

use super::super::effects::ShipFx;
use super::super::fixed::fx;
use super::super::fleet_draw::{DrawnShip, ShipDraw};
use super::super::geo::View;
use super::super::ship::{Rig, Sails, ShipLook};
use super::tests::{BLACK, Dot, at, at_ms, at_sea, canvas, fish_dots, gull_dots};
use super::{paint_catch, paint_fish, paint_gulls};

/// The pixels a heavy ship draws at each of 100 ticks.
fn frames(view: &View) -> Vec<HashSet<Dot>> {
    let drawn = at_sea();
    let dories = [(250, 240)];
    let c = at(&drawn, &dories, 3);
    (0..100)
        .map(|n| {
            let t = at_ms(n * 200);
            let mut set: HashSet<Dot> = fish_dots(view, &c, t).into_iter().collect();
            set.extend(
                gull_dots(view, &c, t)
                    .into_iter()
                    .map(|(x, y)| (x, y, BLACK, 0)),
            );
            set
        })
        .collect()
}

#[test]
fn a_heavy_ship_changes_few_pixels_between_frames_and_stays_in_its_box() {
    for (k, bound) in [(1, 24), (2, 48)] {
        let view = View::new(k);
        let all = frames(&view);
        let worst = all
            .windows(2)
            .map(|w| w[0].symmetric_difference(&w[1]).count())
            .max()
            .unwrap_or(0);
        assert!(worst > 0 && worst <= bound, "k {k}: {worst}");
        let reach = view.len(fx(30), 6);
        for (x, y, _, _) in all.iter().flatten() {
            let near_hull = (x - 160).abs() <= reach + 8 && *y > 190 && *y <= 270 + reach / 2 + 2;
            let near_dory = (x - 250).abs() <= 8 && (y - 240).abs() <= 8;
            assert!(near_hull || near_dory, "k {k}: {x},{y}");
        }
    }
}

#[test]
fn paint_catch_draws_each_ship_by_its_own_key_and_level() {
    let view = View::new(2);
    let ship = |key: u64, catch: u8| ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: Sails::Set,
            ports_lit: 0,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: key,
        },
        x: 0,
        y: 0,
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key,
        fx: ShipFx {
            catch,
            ..ShipFx::default()
        },
    };
    let ships = [ship(7, 3), ship(8, 0)];
    let a = at_sea();
    let b = DrawnShip {
        x0: 400,
        x1: 440,
        ..a
    };
    let dories = [vec![(250, 240)], vec![]];
    let mut together = canvas(&view);
    let t = at_ms(1_000);
    paint_catch(&mut together, &view, &ships, &[a, b], &dories, t);
    let mut alone = canvas(&view);
    let one = at(&a, &dories[0], 3);
    paint_fish(&mut alone, &view, &one, t);
    paint_gulls(&mut alone, &view, &one, t);
    assert_eq!(together, alone);
    assert!(together.pixels().iter().any(|p| *p != BLACK));
}
