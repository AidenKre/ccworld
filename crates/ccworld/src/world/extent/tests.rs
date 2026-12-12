//! Tests of the box a ship's frame has to hold.

use super::*;

#[test]
fn the_union_of_two_boxes_holds_both() {
    let a = Rect {
        x0: 0,
        y0: 5,
        x1: 10,
        y1: 20,
    };
    let b = Rect {
        x0: -3,
        y0: 8,
        x1: 7,
        y1: 30,
    };
    assert_eq!(
        a.union(b),
        Rect {
            x0: -3,
            y0: 5,
            x1: 10,
            y1: 30
        }
    );
    assert_eq!(a.union(a), a);
}

use super::super::dory::{DoryPhase, Water, dory_box, dory_margin, dory_size};
use super::super::effects::{OLD_MS, ShipFx};
use super::super::scene::{Scene, SceneInput};
use super::super::ship::{Rig, Sails, ShipLook};
use ccworld_term::Rgb;

fn draw_at(view: &View, at: (i32, i32), fx: ShipFx) -> ShipDraw {
    let (x, y) = view.to_world(at.0, at.1);
    ShipDraw {
        look: ShipLook {
            rig: Rig::Ship,
            sails: Sails::Half,
            ports_lit: 128,
            ports_red: false,
            flag: None,
            masthead: Some(Rgb::new(255, 214, 110)),
            seed: 3,
        },
        x,
        y,
        mirror: false,
        wake: false,
        cable: true,
        phase: 0,
        key: 3,
        fx,
    }
}

/// A sprite whose box is 100..=140 across and 50..=60 down, at rest.
const SPRITE: DrawnShip = DrawnShip {
    x0: 100,
    top: 50,
    x1: 140,
    waterline: 60,
    spot: (120, 58),
    body: Rect {
        x0: 104,
        y0: 50,
        x1: 136,
        y1: 60,
    },
    bare: Rect {
        x0: 104,
        y0: 50,
        x1: 136,
        y1: 60,
    },
};

fn reach_of(k: i32, fx: ShipFx, extra: &[Rect]) -> Rect {
    let view = View::new(k);
    ship_reach(
        &view,
        &Water::for_view(&view),
        &draw_at(&view, (120 * k, 140 * k), fx),
        &SPRITE,
        extra,
    )
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
    Rect { x0, y0, x1, y1 }
}

#[test]
fn a_ship_at_rest_has_room_for_its_shadow_bob_flag_and_reflection() {
    assert_eq!(reach_of(1, ShipFx::default(), &[]), rect(97, 49, 143, 65));
    assert_eq!(reach_of(2, ShipFx::default(), &[]), rect(95, 48, 145, 68));
}

#[test]
fn a_burning_ship_has_room_for_its_smoke() {
    let burning = ShipFx {
        error_ms: Some(OLD_MS),
        ..ShipFx::default()
    };
    assert_eq!(reach_of(1, burning, &[]), rect(97, 38, 143, 65));
    assert_eq!(reach_of(2, burning, &[]), rect(95, 25, 145, 68));
}

#[test]
fn each_dory_out_has_room_for_its_bow_lantern_and_its_drift() {
    let mut fx = ShipFx::default();
    fx.crew.phases[0] = DoryPhase::Out;
    let view = View::new(2);
    let draw = draw_at(&view, (120 * 2, 140 * 2), fx);
    let water = Water::for_view(&view);
    let (x, y) = dory_rest_points(&view, &water, &draw)[0];
    // The boat's own box, 13 by 11 pixels at this zoom, with five pixels of lantern glow and
    // three of sway round it: the hull is put far away on the sides not under test, so the dory
    // alone sets the box.
    assert_eq!(dory_size(&view), 13);
    let (bx0, by0, bx1, by1) = dory_box(&view, (x, y));
    let room = dory_margin(&view);
    assert_eq!((bx1 - bx0 + 1, by1 - by0 + 1, room), (13, 11, 8));
    let far = |at: i32| DrawnShip {
        x0: at,
        top: at,
        x1: at + 1,
        waterline: at + 1,
        spot: (at, at),
        body: Rect {
            x0: at,
            y0: at,
            x1: at + 1,
            y1: at + 1,
        },
        bare: Rect {
            x0: at,
            y0: at,
            x1: at + 1,
            y1: at + 1,
        },
    };
    let from_low = ship_reach(&view, &water, &draw, &far(1_000), &[]);
    assert_eq!((from_low.x0, from_low.y0), (bx0 - room, by0 - room));
    let from_high = ship_reach(&view, &water, &draw, &far(-1_000), &[]);
    assert_eq!((from_high.x1, from_high.y1), (bx1 + room, by1 + room));
    // A dory aboard is part of the hull.
    let mut aboard = ShipFx::default();
    aboard.crew.phases[0] = DoryPhase::Aboard;
    assert_eq!(reach_of(2, aboard, &[]), rect(95, 48, 145, 68));
}

#[test]
fn extra_boxes_grow_the_reach_and_never_shrink_it() {
    let wide = rect(80, 30, 150, 90);
    assert_eq!(reach_of(1, ShipFx::default(), &[wide]), wide);
    let inside = rect(100, 52, 120, 58);
    assert_eq!(
        reach_of(1, ShipFx::default(), &[inside]),
        rect(97, 49, 143, 65)
    );
}

/// The pixels a ship changes: its scene minus the same scene without it.
fn ink(k: i32, t_ms: u64, ship: &ShipDraw) -> (Vec<(i32, i32)>, DrawnShip, i32) {
    let paint = |ships: &[ShipDraw]| {
        let mut scene = Scene::new(k);
        let input = SceneInput {
            t_ms,
            ships,
            spotlight: None,
            alarm: false,
            ice: 0,
        };
        let (canvas, drawn) = scene.paint(&input);
        (canvas.pixels().to_vec(), drawn, canvas.width())
    };
    let (bare, _, w) = paint(&[]);
    let (with, drawn, _) = paint(std::slice::from_ref(ship));
    let changed = (0..with.len())
        .filter(|&i| with[i] != bare[i])
        .map(|i| {
            (
                i32::try_from(i).unwrap_or(0) % w,
                i32::try_from(i).unwrap_or(0) / w,
            )
        })
        .collect();
    (changed, drawn[0], w)
}

#[test]
fn everything_a_resting_ship_draws_lies_inside_its_reach() {
    let burning = ShipFx {
        error_ms: Some(OLD_MS),
        ..ShipFx::default()
    };
    let mut crewed = ShipFx::default();
    crewed.crew.phases[..4].fill(DoryPhase::Out);
    crewed.crew.phases[4] = DoryPhase::Lowering { ms: 600 };
    let mut drawn_any = 0;
    for (k, fx) in [
        (1, ShipFx::default()),
        (2, ShipFx::default()),
        (1, crewed),
        (2, crewed),
        (2, burning),
    ] {
        let view = View::new(k);
        let ship = draw_at(&view, (60 * k, 140 * k), fx);
        let water = Water::for_view(&view);
        for t_ms in [0, 700, 1_900, 2_600, 9_100] {
            let (changed, sprite, _) = ink(k, t_ms, &ship);
            let reach = ship_reach(&view, &water, &ship, &sprite, &[]);
            for &(x, y) in &changed {
                assert!(
                    (reach.x0..=reach.x1).contains(&x) && (reach.y0..=reach.y1).contains(&y),
                    "k={k} t={t_ms}: pixel {x},{y} outside {reach:?}"
                );
            }
            drawn_any += changed.len();
        }
    }
    assert!(drawn_any > 1_000, "{drawn_any}");
}
