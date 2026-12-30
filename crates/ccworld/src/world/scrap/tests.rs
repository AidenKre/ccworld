//! Tests for the scrap of net: its picture, its dyes, and what it keeps clear of on the sea.

use super::*;
use crate::world::dory::{Crew, DoryPhase, Water, dory_box, place_dories};
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::fleet_draw::{DrawnShip, ShipDraw, paint_fleet};
use crate::world::geo::{CX, CY, View};
use crate::world::layout::CALM;
use crate::world::ship::{FLAG_BLOCKED, FLAG_ERROR, LANTERN_DONE, Rig, Sails, ShipLook, hull_len};

const SEA: Rgb = Rgb::new(10, 20, 40);

/// The scrap on a canvas of 12 by 8 pixels a scale, its stern column and waterline row at
/// `stern`, a line a row.
fn drawn(k: i32, stern: (i32, i32), dir: i32, ship: &dyn Fn(i32, i32) -> bool) -> Vec<String> {
    let mut c = Canvas::new(12 * k, 8 * k);
    paint_scrap(&mut c, k, stern, dir, DYES[0], ship);
    let wet = shade(DYES[0], WET);
    let mark = |p: &Rgb| match *p {
        p if p == DYES[0] => 'o',
        p if p == wet => 'u',
        TWINE => 'x',
        _ => '.',
    };
    let rows = c.pixels().chunks(usize::try_from(12 * k).unwrap());
    rows.map(|row| row.iter().map(mark).collect()).collect()
}

#[test]
fn it_hangs_from_the_stern_and_trails_behind_a_ship_facing_right() {
    let want = [
        "............",
        "....oo......",
        "....uu......",
        "...x.x......",
        "..xoox......",
        ".x.uu.xx.oo.",
        "..x.x.x.xuu.",
        "............",
    ];
    assert_eq!(drawn(1, (6, 4), -1, &|_, _| false), want);
    let mirrored: Vec<String> = want.iter().map(|r| r.chars().rev().collect()).collect();
    assert_eq!(drawn(1, (5, 4), 1, &|_, _| false), mirrored);
}

#[test]
fn on_a_picture_twice_as_large_every_pixel_is_four() {
    let doubled: Vec<String> = drawn(1, (6, 4), -1, &|_, _| false)
        .iter()
        .flat_map(|row| {
            let wide: String = row.chars().flat_map(|c| [c, c]).collect();
            [wide.clone(), wide]
        })
        .collect();
    assert_eq!(drawn(2, (12, 9), -1, &|_, _| false), doubled);
}

#[test]
fn no_pixel_of_the_ship_is_painted_over() {
    let ship = |x: i32, y: i32| x == 4 || y == 5;
    let mut want = drawn(1, (6, 4), -1, &|_, _| false);
    for (y, row) in (0..).zip(&mut want) {
        let kept = (0..).zip(row.chars());
        *row = kept
            .map(|(x, c)| if ship(x, y) { '.' } else { c })
            .collect();
    }
    assert_eq!(drawn(1, (6, 4), -1, &ship), want);
}

#[test]
fn each_net_has_a_dye_of_its_own_until_they_run_out_and_then_plain_cork() {
    assert_eq!([0, 1, 2, 3].map(corks), DYES);
    assert_eq!([4, 5, u32::MAX].map(corks), [UNDYED; 3]);
}

/// How far apart two colours are: the sum of their channels' differences.
fn apart(a: Rgb, b: Rgb) -> u32 {
    [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
        .map(|(p, q)| u32::from(p.abs_diff(q)))
        .iter()
        .sum()
}

#[test]
fn the_corks_are_told_from_each_other_and_from_what_else_is_bright_on_a_ship() {
    let all: Vec<Rgb> = DYES.into_iter().chain([UNDYED]).collect();
    for (i, &a) in all.iter().enumerate() {
        for &b in &all[..i] {
            assert!(apart(a, b) >= 120, "{a:?} {b:?}");
        }
    }
    for dye in DYES {
        for other in [
            FLAG_BLOCKED,
            FLAG_ERROR,
            LANTERN_DONE,
            Rgb::new(255, 145, 0),
        ] {
            assert!(apart(dye, other) >= 120, "{dye:?} {other:?}");
        }
    }
}

/// A ship of `rig` at world `at`, trailing a net or not.
fn ship(rig: Rig, at: (i32, i32), mirror: bool, net: bool) -> ShipDraw {
    ShipDraw {
        look: ShipLook {
            rig,
            sails: Sails::Furled,
            ports_lit: 256,
            ports_red: false,
            flag: Some(FLAG_BLOCKED),
            masthead: None,
            seed: 1,
        },
        x: at.0,
        y: at.1,
        mirror,
        wake: false,
        cable: false,
        phase: 0,
        key: 1,
        fx: ShipFx {
            corks: net.then_some(DYES[0]),
            ..ShipFx::default()
        },
    }
}

/// The fleet on a flat sea at scene time 0.
fn sea(view: &View, ships: &[ShipDraw]) -> (Canvas, Vec<DrawnShip>) {
    let mut c = Canvas::new(view.w, view.h);
    c.rect((0, 0), (view.w - 1, view.h - 1), SEA, 256);
    let boxes = paint_fleet(&mut c, view, ships, 0);
    (c, boxes)
}

/// The pixels in which `a` and `b` differ, with what each holds there.
fn changed(a: &Canvas, b: &Canvas) -> Vec<((i32, i32), Rgb, Rgb)> {
    let places = (0..a.height()).flat_map(|y| (0..a.width()).map(move |x| (x, y)));
    let both = a.pixels().iter().zip(b.pixels());
    let all = places.zip(both).filter(|(_, (p, q))| p != q);
    all.map(|(at, (p, q))| (at, *p, *q)).collect()
}

const RIGS: [Rig; 3] = [Rig::Ship, Rig::Brig, Rig::Sloop];

#[test]
fn it_lies_at_the_stern_of_every_rig_and_shows_all_three_corks() {
    let view = View::new(1);
    for (rig, mirror) in RIGS.into_iter().flat_map(|r| [(r, false), (r, true)]) {
        let (bare, at) = sea(&view, &[ship(rig, (CX, CY), mirror, false)]);
        let (netted, same) = sea(&view, &[ship(rig, (CX, CY), mirror, true)]);
        assert_eq!(at, same, "the boxes are the ship's alone");
        let hull = at[0].bare;
        let pixels = changed(&bare, &netted);
        let dyed = pixels.iter().filter(|p| p.2 == DYES[0]).count();
        assert_eq!(dyed, 6, "{rig:?} {mirror}");
        for ((x, y), ..) in pixels {
            let out = if mirror { x - hull.x1 } else { hull.x0 - x };
            assert!((-4..=5).contains(&out), "{rig:?} {mirror} {x} {y}");
            // Hidden by the hull where they would share a pixel, so under it only below.
            assert!(out > 0 || y >= at[0].waterline, "{rig:?} {mirror} {x} {y}");
            assert!((-3..=2).contains(&(y - at[0].waterline)));
        }
    }
}

#[test]
fn no_dory_rows_or_fishes_over_it() {
    let view = View::new(1);
    let phases = [
        DoryPhase::Out,
        DoryPhase::Lowering { ms: 0 },
        DoryPhase::Lowering { ms: 900 },
        DoryPhase::Hauling { ms: 1_999 },
    ];
    let (water, mut met) = (Water::for_view(&view), 0);
    for (rig, mirror) in RIGS.into_iter().flat_map(|r| [(r, false), (r, true)]) {
        let at = (fx(-36), fx(65));
        let (bare, _) = sea(&view, &[ship(rig, at, mirror, false)]);
        let (netted, boxes) = sea(&view, &[ship(rig, at, mirror, true)]);
        let net = changed(&bare, &netted);
        assert!(net.len() > 20);
        for phase in phases {
            let mut out = ship(rig, at, mirror, true);
            out.fx.crew = Crew {
                phases: [phase; 12],
            };
            for t in (0..16 * 256).step_by(512) {
                for dory in place_dories(&view, &water, &out, &boxes[0], t) {
                    let (x0, y0, x1, y1) = dory_box(&view, dory.at);
                    met += 1;
                    let on = |(x, y): (i32, i32)| (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
                    assert!(
                        !net.iter().any(|p| on(p.0)),
                        "{rig:?} {mirror} {phase:?} {t}"
                    );
                }
            }
        }
    }
    assert!(met > 100);
}

#[test]
fn in_a_row_at_the_gray_dock_it_covers_nothing_of_the_ship_behind() {
    let view = View::new(1);
    let berth = |i: usize, net| ship(Rig::Ship, (CALM[i].x, CALM[i].y), false, net);
    let (bare, at) = sea(&view, &[berth(0, false), berth(1, false)]);
    let (netted, _) = sea(&view, &[berth(0, false), berth(1, true)]);
    let pixels = changed(&bare, &netted);
    assert!(pixels.len() > 20);
    for ((x, y), under, now) in pixels {
        assert!(under.b > under.r, "{x} {y}: {under:?} is timber, not water");
        let cork = now != TWINE;
        assert!(!cork || x > at[0].bare.x1, "a cork at {x} {y}");
    }
    assert!(hull_len(Rig::Ship) == fx(34), "the longest hull");
}
