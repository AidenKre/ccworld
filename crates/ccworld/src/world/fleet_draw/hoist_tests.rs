//! Tests of the signal flag a ship flies: running up its halyard, rippling, flying to the bow,
//! and the fire that stands on a bobbing hull.

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::dory::Water;
use super::super::effects::ShipFx;
use super::super::fixed::{Fx, ONE, fx};
use super::super::geo::{CX, CY, View};
use super::super::ship::{FLAG_BLOCKED, FLAG_ERROR, Rig, Sails, ShipLook, flag};
use super::{
    BOB_RATE, HOIST_MS, Hoist, ShipDraw, SpriteCache, bob_row, flag_pose, hoist_ms, paint_fleet,
    paint_fleet_cached,
};

const SEA: Rgb = Rgb::new(10, 20, 40);

fn flown(colour: Option<Rgb>) -> ShipDraw {
    ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: Sails::Set,
            ports_lit: 0,
            ports_red: false,
            flag: colour,
            masthead: None,
            seed: 3,
        },
        x: CX,
        y: CY,
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key: 5,
        fx: ShipFx::default(),
    }
}

fn canvas(view: &View) -> Canvas {
    let mut c = Canvas::new(view.w, view.h);
    c.rect((0, 0), (view.w - 1, view.h - 1), SEA, 256);
    c
}

/// Every pixel of `c` that is exactly `colour`, row by row.
fn marks(c: &Canvas, colour: Rgb) -> Vec<(i32, i32)> {
    let w = c.width();
    (0..c.pixels().len())
        .filter(|&i| c.pixels()[i] == colour)
        .map(|i| {
            (
                i32::try_from(i).unwrap_or(0) % w,
                i32::try_from(i).unwrap_or(0) / w,
            )
        })
        .collect()
}

/// Paints `ships` at `t` through `cache`.
fn cached(view: &View, ships: &[ShipDraw], t: Fx, cache: &mut SpriteCache) -> Canvas {
    let mut c = canvas(view);
    paint_fleet_cached(&mut c, view, &Water::for_view(view), ships, t, cache);
    c
}

/// Paints `ships` at `t` with a flag at the top of its halyard, as `paint_fleet` does.
fn fresh(view: &View, ships: &[ShipDraw], t: Fx) -> Canvas {
    let mut c = canvas(view);
    paint_fleet(&mut c, view, ships, t);
    c
}

/// `marks` moved down `dy` rows.
fn lowered(m: &[(i32, i32)], dy: i32) -> Vec<(i32, i32)> {
    m.iter().map(|&(x, y)| (x, y + dy)).collect()
}

#[test]
fn a_hoist_lasts_1400_ms_and_is_nothing_once_it_is_over_or_the_clock_has_wrapped() {
    assert_eq!(HOIST_MS, 1_400);
    assert_eq!(hoist_ms(0, 0), Some(0));
    assert_eq!(hoist_ms(0, 64), Some(250));
    assert_eq!(hoist_ms(10, 358), Some(1_359));
    assert_eq!(hoist_ms(0, 358), Some(1_398));
    assert_eq!(hoist_ms(0, 359), None);
    assert_eq!(hoist_ms(100, 50), None, "the clock wrapped");
}

#[test]
fn a_flag_slows_as_it_nears_the_top_of_its_halyard() {
    let at = |time: Fx| {
        Hoist {
            key: 1,
            flag: Some(FLAG_BLOCKED),
            since: Some(0),
        }
        .raised(time)
    };
    let steps: Vec<Fx> = [0, 64, 128, 256, 358].map(at).to_vec();
    assert_eq!(steps, [0, 83, 150, 235, 256]);
    assert_eq!(at(359), ONE, "done");
    assert_eq!(at(10_000), ONE);
    // It climbs fastest at the start and least in the last 400 ms.
    assert!(steps[1] - steps[0] > steps[4] - steps[3], "{steps:?}");
    let settled = Hoist {
        key: 1,
        flag: Some(FLAG_BLOCKED),
        since: None,
    };
    assert_eq!(
        settled.raised(0),
        ONE,
        "a flag with no hoist running is at the top"
    );
}

#[test]
fn a_ship_that_shows_a_new_flag_hoists_it_and_every_other_case_is_at_the_top() {
    let (b, e) = (Some(FLAG_BLOCKED), Some(FLAG_ERROR));
    let mut cache = SpriteCache::default();
    let key = 7;
    let since = |c: &SpriteCache, f: Option<Rgb>, t: Fx| c.hoist(key, f, t).since;
    assert_eq!(since(&cache, b, 50), None, "first seen flagged: at the top");
    assert_eq!(
        cache.hoist(key, b, 50),
        Hoist {
            key,
            flag: b,
            since: None
        }
    );
    cache.hoists = vec![Hoist {
        key,
        flag: None,
        since: None,
    }];
    assert_eq!(
        since(&cache, b, 50),
        Some(50),
        "seen without, now with: hoists"
    );
    assert_eq!(since(&cache, None, 50), None);
    assert_eq!(since(&cache, e, 50), Some(50));
    cache.hoists = vec![Hoist {
        key: 8,
        flag: None,
        since: None,
    }];
    assert_eq!(
        since(&cache, b, 50),
        None,
        "another ship's last frame says nothing"
    );
    cache.hoists = vec![Hoist {
        key,
        flag: b,
        since: Some(50),
    }];
    assert_eq!(since(&cache, b, 60), Some(50), "carries on");
    assert_eq!(
        since(&cache, b, 50 + 358),
        Some(50),
        "until the last moment"
    );
    assert_eq!(since(&cache, b, 50 + 359), None, "then it is up");
    assert_eq!(since(&cache, b, 20), None, "or the clock wrapped");
    assert_eq!(
        since(&cache, e, 60),
        Some(60),
        "a different flag is hoisted afresh"
    );
    assert_eq!(since(&cache, None, 60), None, "no flag, no hoist");
    cache.hoists = vec![Hoist {
        key,
        flag: b,
        since: None,
    }];
    assert_eq!(since(&cache, b, 60), None);
    assert_eq!(since(&cache, e, 60), Some(60));
}

#[test]
fn the_flag_ripples_a_pose_every_600_ms_and_each_ship_starts_in_its_own() {
    let at = |ms: i32| ms * 256 / 1000;
    assert_eq!(flag_pose(0, 0), 0);
    assert_eq!(flag_pose(0, 1), 1);
    assert_eq!(flag_pose(0, 7), 3);
    assert_eq!(flag_pose(0, 4), 0);
    // A time just short of a pose is that pose: ticks are rounded down on the way here.
    assert_eq!(flag_pose(at(440), 0), 0);
    assert_eq!(flag_pose(at(460), 0), 1);
    assert_eq!(flag_pose(at(590), 0), 1);
    assert_eq!(flag_pose(at(1_100), 0), 2);
    assert_eq!(flag_pose(at(2_100), 0), 3);
    assert_eq!(flag_pose(at(2_380), 0), 0, "2.4 s round");
    assert_eq!(flag_pose(at(2_380), 3), 3);
    assert_eq!(flag_pose(at(1_100), 3), 1);
    assert_eq!(i64::from(flag::POSES) * 600, 2_400);
}

#[test]
fn a_flag_that_appears_on_a_ship_in_the_picture_climbs_its_halyard_and_stops_at_the_top() {
    let view = View::new(2);
    let (plain, blue) = (flown(None), flown(Some(FLAG_BLOCKED)));
    let mut cache = SpriteCache::default();
    cached(&view, std::slice::from_ref(&plain), 0, &mut cache);
    let t0: Fx = 100;
    let run = {
        let c = cached(&view, std::slice::from_ref(&blue), t0, &mut cache);
        let up = fresh(&view, std::slice::from_ref(&blue), t0);
        let run = cache.kept[0].halyard;
        assert_eq!(
            marks(&c, FLAG_BLOCKED),
            lowered(&marks(&up, FLAG_BLOCKED), run.deck - run.top)
        );
        assert_ne!(c, up);
        run
    };
    let mut last = run.deck;
    for dt in [64, 128, 256] {
        let t = t0 + dt;
        let c = cached(&view, std::slice::from_ref(&blue), t, &mut cache);
        let up = fresh(&view, std::slice::from_ref(&blue), t);
        let raised = Hoist {
            key: 5,
            flag: Some(FLAG_BLOCKED),
            since: Some(t0),
        }
        .raised(t);
        let row = run.deck + (run.top - run.deck) * raised / ONE;
        assert_eq!(
            marks(&c, FLAG_BLOCKED),
            lowered(&marks(&up, FLAG_BLOCKED), row - run.top),
            "dt={dt}"
        );
        assert!(row < last, "the flag keeps climbing: {row} after {last}");
        last = row;
    }
    // Once the hoist is over the picture is the one `paint_fleet` draws.
    for t in [t0 + 359, t0 + 600] {
        assert_eq!(
            cached(&view, std::slice::from_ref(&blue), t, &mut cache),
            fresh(&view, std::slice::from_ref(&blue), t)
        );
    }
}

#[test]
fn a_flag_present_when_the_picture_opens_or_a_ship_returns_is_already_at_the_top() {
    let view = View::new(2);
    let blue = flown(Some(FLAG_BLOCKED));
    let mut cache = SpriteCache::default();
    assert_eq!(
        cached(&view, std::slice::from_ref(&blue), 40, &mut cache),
        fresh(&view, std::slice::from_ref(&blue), 40)
    );
    // The ship leaves the picture for a frame and comes back with its flag.
    cached(&view, &[], 80, &mut cache);
    assert_eq!(
        cached(&view, std::slice::from_ref(&blue), 120, &mut cache),
        fresh(&view, std::slice::from_ref(&blue), 120)
    );
    // A different flag on a ship in the picture starts at the deck again.
    let red = flown(Some(FLAG_ERROR));
    let c = cached(&view, std::slice::from_ref(&red), 160, &mut cache);
    let up = fresh(&view, std::slice::from_ref(&red), 160);
    let run = cache.kept[0].halyard;
    assert_eq!(
        marks(&c, FLAG_ERROR),
        lowered(&marks(&up, FLAG_ERROR), run.deck - run.top)
    );
    assert_eq!(marks(&c, FLAG_BLOCKED).len(), 0);
}

#[test]
fn a_flag_flies_towards_the_bow_and_a_mirrored_ship_flies_it_to_the_left() {
    for k in [1, 2] {
        let view = View::new(k);
        let right = flown(Some(FLAG_BLOCKED));
        let mut left = right.clone();
        left.mirror = true;
        let there = marks(
            &fresh(&view, std::slice::from_ref(&right), 77),
            FLAG_BLOCKED,
        );
        let back = marks(&fresh(&view, &[left], 77), FLAG_BLOCKED);
        assert_ne!(there.len(), 0, "k={k}");
        let centre = view.to_screen(right.x, right.y).0;
        let mut mirrored: Vec<(i32, i32)> =
            there.iter().map(|&(x, y)| (2 * centre - x, y)).collect();
        mirrored.sort_by_key(|&(x, y)| (y, x));
        assert_eq!(back, mirrored, "k={k}: the mirror of the right-flying flag");
        assert!(
            there.iter().all(|&(x, _)| x > centre),
            "k={k}: towards the bow"
        );
        assert!(back.iter().all(|&(x, _)| x < centre));
    }
}

#[test]
fn a_burning_ships_flames_stand_on_the_deck_as_the_hull_bobs() {
    for k in [1, 2] {
        let view = View::new(k);
        let mut burning = flown(None);
        burning.fx.error_ms = Some(5_000);
        burning.phase = 300;
        let mut bobs = Vec::new();
        for t in [0, 120, 240, 360, 480, 600] {
            let mut c = canvas(&view);
            let drawn = paint_fleet(&mut c, &view, std::slice::from_ref(&burning), t)[0];
            let x = drawn.x0 + (drawn.x1 - drawn.x0) * 2 / 4;
            let heart = Rgb::new(255, 214, 110);
            let foot = (0..view.h).rev().find(|&y| c.get(x, y) == Some(heart));
            let bob = bob_row(BOB_RATE, k, burning.phase, t);
            bobs.push(bob);
            assert_eq!(
                foot,
                Some(drawn.waterline + bob - view.len(fx(7), 3)),
                "k={k} t={t}"
            );
        }
        assert!(
            bobs.iter().min() < bobs.iter().max(),
            "k={k}: the hull bobs {bobs:?}"
        );
    }
}
