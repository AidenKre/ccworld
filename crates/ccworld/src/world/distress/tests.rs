use crate::world::extent::Rect;
use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::effects::{OLD_MS, ShipFx};
use super::super::fixed::{CLOCK_WRAP_MS, Fx, fx};
use super::super::fleet_draw::{BOB_PERIOD, BOB_RATE, DrawnShip, ShipDraw, bob_row, paint_fleet};
use super::super::geo::{CX, CY, View};
use super::super::rng::hash2;
use super::super::ship::{Rig, Sails, ShipLook};
use super::{
    CATCH_MS, FIRE_FROM_MS, FLAME, FLARE_FALL_MS, FLARE_RISE_MS, SMOKE_MS, STEP_MS, STEPS, flame,
    lean, paint_fire, paint_flare, smoke, spark,
};
use crate::model::types::{Activity, FleetView, Session};
use crate::ui::compose::{ComposeInput, Composer};
use ccworld_term::{Cell, Frame};
use std::path::PathBuf;

const SEA: Rgb = Rgb::new(10, 20, 40);
const BLACK: Rgb = Rgb::new(0, 0, 0);
const WHITE: Rgb = Rgb::new(255, 255, 255);

fn boxed() -> DrawnShip {
    DrawnShip {
        x0: 100,
        top: 100,
        x1: 180,
        waterline: 150,
        spot: (140, 145),
        body: Rect {
            x0: 100,
            y0: 100,
            x1: 180,
            y1: 150,
        },
        bare: Rect {
            x0: 100,
            y0: 100,
            x1: 180,
            y1: 150,
        },
    }
}

fn canvas(view: &View, fill: Rgb) -> Canvas {
    let mut c = Canvas::new(view.w, view.h);
    c.rect((0, 0), (view.w - 1, view.h - 1), fill, 256);
    c
}

fn sum(p: Rgb) -> u32 {
    u32::from(p.r) + u32::from(p.g) + u32::from(p.b)
}

/// The scene time of `ms` milliseconds, in 1/256 s.
fn at_ms(ms: i32) -> Fx {
    ms * 256 / 1000
}

fn flare(k: i32, ms: u64) -> Canvas {
    let view = View::new(k);
    let mut c = canvas(&view, BLACK);
    paint_flare(&mut c, &view, &boxed(), ms);
    c
}

/// The topmost row of the brightest pixel.
fn brightest_row(c: &Canvas) -> i32 {
    let mut best = (0, 0);
    for y in 0..c.height() {
        for x in 0..c.width() {
            let s = sum(c.get(x, y).unwrap_or_default());
            if s > best.0 {
                best = (s, y);
            }
        }
    }
    best.1
}

fn lit(c: &Canvas) -> usize {
    c.pixels().iter().filter(|p| **p != BLACK).count()
}

#[test]
fn the_flare_starts_as_a_red_pixel_at_the_top_of_the_box() {
    for k in [1, 2] {
        let c = flare(k, 0);
        let p = c.get(140, 100).unwrap_or_default();
        assert!(p.r > 2 * p.g && p.r > 200, "k={k}: {p:?}");
    }
}

#[test]
fn the_flare_peaks_a_climb_above_the_start() {
    for k in [1, 2] {
        let view = View::new(k);
        let climb = view.len(fx(36), 12);
        let row = brightest_row(&flare(k, FLARE_RISE_MS));
        assert!(
            (100 - climb - row).abs() <= 1,
            "k={k} row {row} climb {climb}"
        );
    }
}

#[test]
fn the_flare_climbs_with_an_ease_out() {
    let rows: Vec<i32> = [0, 300, 600, 900, 1200]
        .map(|ms| brightest_row(&flare(2, ms)))
        .to_vec();
    assert!(rows.windows(2).all(|w| w[1] < w[0]), "{rows:?}");
    // Ease-out: the first quarter climbs more than the last.
    assert!(rows[0] - rows[1] > rows[3] - rows[4], "{rows:?}");
}

#[test]
fn the_flare_falls_and_fades_then_is_gone() {
    let view = View::new(2);
    let peak = flare(2, FLARE_RISE_MS);
    let mid = flare(2, FLARE_RISE_MS + FLARE_FALL_MS / 2);
    assert!(brightest_row(&mid) > brightest_row(&peak));
    let top = |c: &Canvas| c.pixels().iter().map(|p| sum(*p)).max().unwrap_or(0);
    assert!(top(&mid) < top(&peak));
    let near_end = flare(2, FLARE_RISE_MS + FLARE_FALL_MS - 100);
    assert!(brightest_row(&near_end) >= 100 - view.len(fx(36), 12) + view.len(fx(10), 4) - 1);
    for ms in [FLARE_RISE_MS + FLARE_FALL_MS, 10_000, OLD_MS] {
        assert_eq!(lit(&flare(2, ms)), 0, "{ms}");
    }
}

#[test]
fn the_flare_leaves_a_grey_trail_below_it_only_while_rising() {
    let view = View::new(2);
    let beyond_glow = view.len(fx(6), 3) + 1;
    assert!(view.len(fx(10), 3) >= beyond_glow);
    let rising = flare(2, 600);
    let falling = flare(2, 2_000);
    let row = brightest_row(&rising);
    let below = rising.get(140, row + beyond_glow).unwrap_or_default();
    assert!(below.r > 0 && below.r.abs_diff(below.b) < 20, "{below:?}");
    let row = brightest_row(&falling);
    assert_eq!(
        falling.get(140, row + beyond_glow).unwrap_or_default(),
        BLACK
    );
}

fn fire(k: i32, ms: u64, t: Fx) -> Canvas {
    let view = View::new(k);
    let mut c = canvas(&view, BLACK);
    paint_fire(&mut c, &view, &boxed(), 0, 7, ms, t);
    c
}

#[test]
fn there_is_no_fire_before_800_ms_and_flames_at_800() {
    assert_eq!(lit(&fire(2, FIRE_FROM_MS - 1, 0)), 0);
    assert!(lit(&fire(2, FIRE_FROM_MS, 0)) > 0);
    assert!(lit(&fire(2, OLD_MS, 0)) > 0);
}

#[test]
fn the_water_below_the_middle_flame_glows() {
    let view = View::new(2);
    let c = fire(2, 5_000, 0);
    let p = c.get(140, 151).unwrap_or_default();
    assert!(p.r > 20 && p.r > p.b, "{p:?}");
    let deep = view.len(fx(8), 3) + 4;
    assert_eq!(c.get(140, 150 + deep).unwrap_or_default(), BLACK);
    assert_eq!(c.get(140, 150).unwrap_or_default(), BLACK);
}

#[test]
fn the_periods_divide_the_scene_clock() {
    for period in [STEP_MS * STEPS, SMOKE_MS] {
        assert_eq!(CLOCK_WRAP_MS % period, 0, "{period}");
    }
    assert_eq!(STEPS % 5, 0, "a spark's five steps");
    assert_eq!(STEPS % 4, 0, "a breath of four steps");
}

#[test]
fn the_work_stays_in_the_box_grown_by_the_reach() {
    for k in [1, 2] {
        let view = View::new(k);
        let b = boxed();
        let before = canvas(&view, BLACK);
        for (ms, t) in [(0, 0), (1_200, 300), (2_500, 777), (5_000, 1_500)] {
            let mut c = before.clone();
            paint_flare(&mut c, &view, &b, ms);
            paint_fire(&mut c, &view, &b, 0, 9, ms, t);
            for y in 0..c.height() {
                for x in 0..c.width() {
                    if c.get(x, y) != before.get(x, y) {
                        let reach = 12 * k + 4;
                        let up = view.len(fx(36), 12) + 8 * k;
                        let ok = (b.x0 - reach..=b.x1 + reach).contains(&x)
                            && (b.top - up..=b.waterline + reach).contains(&y);
                        assert!(ok, "k={k} ({x},{y}) at {ms} ms");
                    }
                }
            }
        }
    }
}

#[test]
fn a_ship_at_the_edge_draws_nothing_outside_the_canvas() {
    let view = View::new(2);
    let edges = [
        (-30, -10, -40, 20),
        (view.w - 20, view.w + 40, 5, view.h - 3),
        (50, 90, view.h - 2, view.h + 30),
    ];
    for (x0, x1, top, waterline) in edges {
        let b = DrawnShip {
            x0,
            top,
            x1,
            waterline,
            spot: (x0, top),
            body: Rect {
                x0,
                y0: top,
                x1,
                y1: waterline,
            },
            bare: Rect {
                x0,
                y0: top,
                x1,
                y1: waterline,
            },
        };
        for ms in [0, 1_000, 3_000, 9_000] {
            let mut c = canvas(&view, BLACK);
            paint_flare(&mut c, &view, &b, ms);
            paint_fire(&mut c, &view, &b, 0, 1, ms, at_ms(1_300));
            assert_eq!(
                c.pixels().len(),
                usize::try_from(view.w * view.h).unwrap_or(0)
            );
        }
    }
}

/// Where in its bob the ship of `ship()` starts, in radians.
const PHASE: i32 = 100;

fn ship(error_ms: Option<u64>) -> ShipDraw {
    ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: Sails::Set,
            ports_lit: 128,
            ports_red: false,
            flag: None,
            masthead: Some(Rgb::new(255, 214, 110)),
            seed: 3,
        },
        x: CX,
        y: CY,
        mirror: false,
        wake: true,
        cable: false,
        phase: PHASE,
        key: 3,
        fx: ShipFx {
            error_ms,
            ..ShipFx::default()
        },
    }
}

fn paint(view: &View, error_ms: Option<u64>, t: Fx) -> (Canvas, DrawnShip) {
    let mut c = canvas(view, SEA);
    let boxes = paint_fleet(&mut c, view, &[ship(error_ms)], t);
    (c, boxes[0])
}

#[test]
fn a_burning_ship_keeps_its_shape_under_the_firelight() {
    for k in [1, 2] {
        let view = View::new(k);
        for n in 0..10 {
            let t = at_ms(n * 1_370 + 50);
            let (calm, b) = paint(&view, None, t);
            let (burning, _) = paint(&view, Some(OLD_MS), t);
            // Where the fire covers what is under it: it is the only thing that changes a
            // white pixel, because light added to white stays white.
            let bob = bob_row(BOB_RATE, k, PHASE, t);
            let mut white = canvas(&view, WHITE);
            paint_fire(&mut white, &view, &b, bob, 3, OLD_MS, t);
            let (mut lit, mut covered, mut all) = (0, 0, 0);
            for y in b.top..=b.waterline {
                for x in b.x0..=b.x1 {
                    let was = calm.get(x, y).unwrap_or_default();
                    let is = burning.get(x, y).unwrap_or_default();
                    all += 1;
                    if is.r >= was.r && is.g >= was.g && is.b >= was.b {
                        lit += i32::from(is != was);
                    } else {
                        covered += 1;
                        let by = white.get(x, y).unwrap_or_default();
                        assert_ne!(by, WHITE, "k={k} t={t}: ({x},{y}) {was:?} to {is:?}");
                    }
                }
            }
            assert!(lit > 30 * k, "k={k} t={t}: firelight on {lit} pixels");
            // Only flame, sparks and smoke darken a pixel, and over pale sails they are a
            // small part of the ship, so its hull, masts and sails still show.
            assert!(covered > 0, "k={k} t={t}: nothing is covered");
            assert!(covered * 8 < all, "k={k} t={t}: {covered} of {all} covered");
        }
    }
}

#[test]
fn a_fresh_error_draws_the_flare_above_the_ship_and_an_old_one_does_not() {
    let view = View::new(2);
    let t = 0;
    let (calm, b) = paint(&view, None, t);
    let (fresh, _) = paint(&view, Some(FLARE_RISE_MS), t);
    let red = (0..b.top)
        .flat_map(|y| (b.x0..=b.x1).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = fresh.get(x, y).unwrap_or_default();
            p.r > 2 * p.g && p.r > 200
        })
        .count();
    assert!(red >= 4, "{red}");
    let (old, _) = paint(&view, Some(OLD_MS), t);
    for y in 0..b.top - 12 {
        for x in 0..view.w {
            assert_eq!(calm.get(x, y), old.get(x, y), "({x},{y})");
        }
    }
}

mod blaze;
mod bob;
mod exact;
mod fire;
