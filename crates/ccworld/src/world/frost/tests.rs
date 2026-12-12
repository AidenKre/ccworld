use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::effects::{OLD_MS, ShipFx};
use super::super::extent::Rect;
use super::super::fixed::{CLOCK_WRAP_MS, Fx, fx};
use super::super::fleet_draw::{DrawnShip, ShipDraw, paint_fleet};
use super::super::geo::{CX, CY, View};
use super::super::ship::{Rig, Sails, ShipLook, ship_sprite};
use super::{COLLAR, FREEZE_MS, ICICLE, frost_share, frost_sprite, paint_ice_collar};

const SEA: Rgb = Rgb::new(10, 20, 40);

fn look(rig: Rig) -> ShipLook {
    ShipLook {
        rig,
        sails: Sails::Set,
        ports_lit: 128,
        ports_red: false,
        flag: None,
        masthead: Some(Rgb::new(255, 214, 110)),
        seed: 3,
    }
}

fn ship(rig: Rig, frozen_ms: Option<u64>) -> ShipDraw {
    ShipDraw {
        look: look(rig),
        x: CX,
        y: CY + fx(10),
        mirror: false,
        wake: false,
        cable: true,
        phase: 300,
        key: 3,
        fx: ShipFx {
            frozen_ms,
            ..ShipFx::default()
        },
    }
}

fn paint(view: &View, draw: ShipDraw, t: Fx) -> (Canvas, DrawnShip) {
    let mut c = Canvas::new(view.w, view.h);
    c.rect((0, 0), (view.w - 1, view.h - 1), SEA, 256);
    let drawn = paint_fleet(&mut c, view, &[draw], t);
    (c, drawn[0])
}

fn luma(p: Rgb) -> i64 {
    (3 * i64::from(p.r) + 6 * i64::from(p.g) + i64::from(p.b)) / 10
}

fn sprite(rig: Rig, len: i32) -> super::Sprite {
    ship_sprite(len, &look(rig)).sprite
}

fn count(s: &super::Sprite, c: Rgb) -> usize {
    s.pixels().iter().filter(|p| **p == Some(c)).count()
}

#[test]
fn the_frost_share_climbs_over_three_seconds_and_holds() {
    assert_eq!(FREEZE_MS, 3_000);
    assert_eq!(frost_share(0), 0);
    assert_eq!(frost_share(1_500), 128);
    assert_eq!(frost_share(3_000), 256);
    assert_eq!(frost_share(9_000), 256);
    assert_eq!(frost_share(OLD_MS), 256);
}

#[test]
fn full_frost_makes_every_opaque_pixel_bluer_and_lighter_and_leaves_the_rest_clear() {
    let before = sprite(Rig::Brig, 40);
    let mut after = before.clone();
    frost_sprite(&mut after, 256, 40);
    for y in 0..before.height() {
        for x in 0..before.width() {
            match (before.get(x, y), after.get(x, y)) {
                (None, None) => {}
                (Some(b), Some(a)) => {
                    assert!(a.b >= b.b && luma(a) >= luma(b), "({x},{y}) {b:?} -> {a:?}");
                }
                other => panic!("({x},{y}) changed transparency: {other:?}"),
            }
        }
    }
    assert_ne!(before, after);
}

#[test]
fn a_frozen_hull_reads_as_ice_not_as_beige() {
    for rig in [Rig::Sloop, Rig::Brig, Rig::Ship] {
        let before = sprite(rig, 60);
        let mut after = before.clone();
        frost_sprite(&mut after, 256, 60);
        let (mut n, mut r1, mut b1, mut l0, mut l1) = (0i64, 0, 0, 0, 0);
        for y in 0..before.height() {
            for x in 0..before.width() {
                let (Some(b), Some(a)) = (before.get(x, y), after.get(x, y)) else {
                    continue;
                };
                // Wood is the warm pixels: red clearly above blue.
                if i32::from(b.r) > i32::from(b.b) + 20 {
                    n += 1;
                    r1 += i64::from(a.r);
                    b1 += i64::from(a.b);
                    l0 += luma(b);
                    l1 += luma(a);
                }
            }
        }
        assert!(n >= 20, "{rig:?}: only {n} wood pixels");
        assert!(
            b1 >= r1,
            "{rig:?}: mean red {} over blue {}",
            r1 / n,
            b1 / n
        );
        assert!(l1 > l0 + n * 20, "{rig:?}: luma {} -> {}", l0 / n, l1 / n);
    }
}

#[test]
fn lit_ports_and_error_colours_stay_warm_while_wood_cools() {
    // The ship's own colours: a lit port, a red port, the error flag, wale and deck.
    let amber = Rgb::new(255, 196, 92);
    let red = Rgb::new(230, 60, 50);
    let flag = Rgb::new(220, 40, 40);
    let wale = Rgb::new(176, 132, 72);
    let deck = Rgb::new(160, 122, 84);
    for (c, warm) in [
        (amber, true),
        (red, true),
        (flag, true),
        (wale, false),
        (deck, false),
    ] {
        let mut s = super::Sprite::new(1, 2);
        s.put(0, 0, c);
        s.put(0, 1, c);
        frost_sprite(&mut s, 256, 1);
        let a = s.get(0, 1).unwrap_or_default();
        assert_eq!(i32::from(a.r) > i32::from(a.b), warm, "{c:?} -> {a:?}");
        if warm {
            assert!(a.r > 150 && a.r - a.b > 60, "{c:?} -> {a:?}");
        }
    }
}

#[test]
fn no_frost_changes_nothing() {
    let before = sprite(Rig::Ship, 50);
    let mut after = before.clone();
    frost_sprite(&mut after, 0, 50);
    assert_eq!(before, after);
}

#[test]
fn pixels_facing_up_frost_twice_as_much_as_covered_ones() {
    let mut s = super::Sprite::new(1, 2);
    let dark = Rgb::new(40, 40, 40);
    s.put(0, 0, dark);
    s.put(0, 1, dark);
    frost_sprite(&mut s, 256, 1);
    let (top, under) = (
        s.get(0, 0).unwrap_or_default(),
        s.get(0, 1).unwrap_or_default(),
    );
    assert_eq!(top, Rgb::new(145, 153, 164));
    assert_eq!(under, Rgb::new(92, 97, 102));
}

#[test]
fn icicles_hang_from_half_frost_and_not_below_it() {
    let before = sprite(Rig::Brig, 40);
    let mut half = before.clone();
    frost_sprite(&mut half, 128, 40);
    let mut less = before.clone();
    frost_sprite(&mut less, 127, 40);
    assert_eq!(count(&less, ICICLE), 0);
    let n = count(&half, ICICLE);
    assert!(n >= 6, "{n} icicle pixels");
    // They hang from the rail, so none is in the top of the sprite.
    for y in 0..before.height() / 2 {
        for x in 0..before.width() {
            assert_ne!(half.get(x, y), Some(ICICLE));
        }
    }
}

#[test]
fn icicles_are_pinned_in_number_and_place() {
    let hung = |rig, len| {
        let mut s = sprite(rig, len);
        frost_sprite(&mut s, 256, len);
        let mut at = Vec::new();
        for y in 0..s.height() {
            for x in 0..s.width() {
                if s.get(x, y) == Some(ICICLE) {
                    at.push((x, y));
                }
            }
        }
        at
    };
    assert_eq!(
        hung(Rig::Brig, 40),
        [
            (40, 32),
            (5, 33),
            (10, 33),
            (15, 33),
            (20, 33),
            (25, 33),
            (30, 33),
            (35, 33),
            (5, 34),
            (15, 34),
            (25, 34),
            (35, 34)
        ]
    );
    assert_eq!(
        hung(Rig::Brig, 80),
        [
            (10, 60),
            (20, 60),
            (30, 60),
            (40, 60),
            (50, 60),
            (60, 60),
            (70, 60),
            (10, 61),
            (30, 61),
            (50, 61),
            (70, 61)
        ]
    );
    assert_eq!(hung(Rig::Brig, 16), vec![]);
}

#[test]
fn a_frozen_ship_does_not_bob_and_a_free_one_does() {
    let view = View::new(2);
    let at = |frozen: Option<u64>, t: Fx| {
        let mut draw = ship(Rig::Brig, frozen);
        draw.phase = 0;
        paint(&view, draw, t).0
    };
    assert_eq!(at(Some(OLD_MS), 0), at(Some(OLD_MS), 192));
    assert_ne!(at(None, 0), at(None, 192));
}

#[test]
fn a_frozen_ship_stays_where_the_clock_wraps() {
    let view = View::new(1);
    let t = Fx::try_from(CLOCK_WRAP_MS / 1000 * 256 / 2).unwrap_or(0);
    let (a, _) = paint(&view, ship(Rig::Sloop, Some(OLD_MS)), 0);
    let (b, _) = paint(&view, ship(Rig::Sloop, Some(OLD_MS)), t);
    assert_eq!(a, b);
}

#[test]
fn the_ice_collar_reaches_past_both_ends_of_the_ship_and_is_floe_coloured() {
    let view = View::new(2);
    let (c, d) = paint(&view, ship(Rig::Brig, Some(OLD_MS)), 0);
    let reach = view.len(fx(4), 2);
    for x in [d.x0 - reach, d.x0 - 1, d.x1 + 1, d.x1 + reach] {
        assert_eq!(c.get(x, d.waterline), Some(COLLAR[0]), "top row at {x}");
        assert_eq!(
            c.get(x, d.waterline + 1),
            Some(COLLAR[1]),
            "second row at {x}"
        );
    }
    assert_eq!(c.get(d.x0 - reach - 1, d.waterline), Some(SEA));
    assert_eq!(c.get(d.x1 + reach + 1, d.waterline + 1), Some(SEA));
}

#[test]
fn the_collar_fades_in_with_the_freeze_and_is_absent_at_zero() {
    let view = View::new(2);
    let drawn = DrawnShip {
        x0: 50,
        top: 20,
        x1: 90,
        waterline: 60,
        spot: (70, 55),
        body: Rect {
            x0: 54,
            y0: 20,
            x1: 86,
            y1: 60,
        },
        bare: Rect {
            x0: 54,
            y0: 20,
            x1: 86,
            y1: 60,
        },
    };
    let mut c = Canvas::new(view.w, view.h);
    c.rect((0, 0), (view.w - 1, view.h - 1), SEA, 256);
    let clean = c.clone();
    paint_ice_collar(&mut c, &view, &drawn, 0);
    assert_eq!(c, clean);
    paint_ice_collar(&mut c, &view, &drawn, 128);
    let half = c.get(70, 60).unwrap_or_default();
    assert!(half.r > SEA.r && half.r < COLLAR[0].r);
}

#[test]
fn a_ship_that_is_not_frozen_paints_no_frost_or_collar() {
    let view = View::new(2);
    let (free, d) = paint(&view, ship(Rig::Ship, None), 0);
    let (iced, _) = paint(&view, ship(Rig::Ship, Some(0)), 0);
    assert_eq!(free.get(d.x0 - 1, d.waterline), Some(SEA));
    assert_eq!(iced.get(d.x0 - 1, d.waterline), Some(SEA));
}

#[test]
fn the_freeze_over_grows_frostier_and_the_full_freeze_is_pinned() {
    let view = View::new(2);
    let sum = |ms: Option<u64>| paint(&view, ship(Rig::Brig, ms), 0).0.checksum();
    assert_ne!(sum(None), sum(Some(1_500)));
    assert_ne!(sum(Some(1_500)), sum(Some(3_000)));
    assert_eq!(sum(Some(3_000)), sum(Some(30_000)));
    assert_eq!(sum(Some(3_000)), 13_388_451_247_723_811_785);
}
