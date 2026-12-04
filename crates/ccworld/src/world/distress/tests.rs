use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::effects::{OLD_MS, ShipFx};
use super::super::fixed::{CLOCK_WRAP_MS, Fx, fx};
use super::super::fleet_draw::{DrawnShip, ShipDraw, paint_fleet};
use super::super::geo::{CX, CY, View};
use super::super::rng::hash2;
use super::super::ship::{Rig, Sails, ShipLook};
use super::{
    FIRE_FROM_MS, FLAME, FLARE_FALL_MS, FLARE_RISE_MS, SMOKE_MS, STEP_MS, paint_fire, paint_flare,
};
use crate::model::types::{Activity, FleetView, Session};
use crate::ui::compose::{ComposeInput, Composer};
use ccworld_term::{Caps, Cell, Frame};
use std::path::PathBuf;

const SEA: Rgb = Rgb::new(10, 20, 40);
const BLACK: Rgb = Rgb::new(0, 0, 0);

fn boxed() -> DrawnShip {
    DrawnShip {
        x0: 100,
        top: 100,
        x1: 180,
        waterline: 150,
        spot: (140, 145),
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
    paint_fire(&mut c, &view, &boxed(), 7, ms, t);
    c
}

#[test]
fn there_is_no_fire_before_800_ms_and_flames_at_800() {
    assert_eq!(lit(&fire(2, FIRE_FROM_MS - 1, 0)), 0);
    assert!(lit(&fire(2, FIRE_FROM_MS, 0)) > 0);
    assert!(lit(&fire(2, OLD_MS, 0)) > 0);
}

fn flame_xs() -> [i32; 3] {
    [120, 140, 160]
}

/// How many pixels of the column at `x` just above the flame base are flame-coloured.
fn flame_height(c: &Canvas, x: i32, base: i32) -> i32 {
    let warm = |p: Rgb| p.r > 150 && p.b < 120;
    (base - 8..=base)
        .filter(|&y| warm(c.get(x, y).unwrap_or_default()))
        .count()
        .try_into()
        .unwrap_or(0)
}

#[test]
fn three_flames_stand_a_quarter_a_half_and_three_quarters_along_the_box() {
    for k in [1, 2] {
        let view = View::new(k);
        let base = 150 - view.len(fx(5), 2);
        let c = fire(k, 5_000, 0);
        for x in flame_xs() {
            assert_eq!(c.get(x, base), Some(FLAME[0]), "k={k} x={x}");
            assert_eq!(c.get(x, base + 1).map(|p| p.r < 150), Some(true));
        }
        assert_eq!(c.get(130, base), Some(BLACK));
    }
}

#[test]
fn the_flames_change_every_step_and_repeat_every_four_seconds() {
    let base = 150 - View::new(2).len(fx(5), 2);
    let heights = |t: Fx| -> Vec<i32> {
        let c = fire(2, 5_000, t);
        flame_xs().map(|x| flame_height(&c, x, base)).to_vec()
    };
    let now = heights(0);
    assert!(now.iter().all(|h| (2..=5).contains(h)), "{now:?}");
    let steps: Vec<Vec<i32>> = (0..10).map(|n| heights(at_ms(n * 400 + 10))).collect();
    assert!(steps.windows(2).all(|w| w[0] != w[1]), "{steps:?}");
    assert!(steps.iter().flatten().all(|h| (2..=5).contains(h)));
    assert_eq!(heights(at_ms(10)), heights(at_ms(4_010)));
    assert_eq!(fire(2, 5_000, at_ms(10)), fire(2, 5_000, at_ms(4_010)));
    assert_eq!(fire(2, 5_000, 0), fire(2, 5_000, at_ms(4_000)));
}

#[test]
fn smoke_rises_over_its_cycle() {
    let view = View::new(2);
    let centroid = |t: Fx| {
        let c = fire(2, 5_000, t);
        let (mut sum_y, mut n) = (0, 0);
        for y in 0..150 {
            for x in 0..c.width() {
                let p = c.get(x, y).unwrap_or_default();
                if p != BLACK && p.b >= p.r {
                    sum_y += y;
                    n += 1;
                }
            }
        }
        assert!(n > 0, "some smoke at {t}");
        sum_y * 100 / n
    };
    let (early, later) = (centroid(0), centroid(at_ms(500)));
    assert!(later < early, "{later} < {early}");
    let reach = view.len(fx(14), 4);
    assert!(early > (150 - view.len(fx(5), 2) - 5 - reach) * 100);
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
    for period in [STEP_MS, 10 * STEP_MS, SMOKE_MS] {
        assert_eq!(CLOCK_WRAP_MS % period, 0, "{period}");
    }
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
            paint_fire(&mut c, &view, &b, 9, ms, t);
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
        };
        for ms in [0, 1_000, 3_000, 9_000] {
            let mut c = canvas(&view, BLACK);
            paint_flare(&mut c, &view, &b, ms);
            paint_fire(&mut c, &view, &b, 1, ms, at_ms(1_300));
            assert_eq!(
                c.pixels().len(),
                usize::try_from(view.w * view.h).unwrap_or(0)
            );
        }
    }
}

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
        phase: 100,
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
fn a_burning_ship_keeps_every_sprite_pixel_outside_the_flame_and_smoke_columns() {
    for k in [1, 2] {
        let view = View::new(k);
        for n in 0..10 {
            let t = at_ms(n * 1_370 + 50);
            let (calm, b) = paint(&view, None, t);
            let (burning, _) = paint(&view, Some(OLD_MS), t);
            let cols: Vec<i32> = (1..=3).map(|p| b.x0 + (b.x1 - b.x0) * p / 4).collect();
            let mut changed = 0;
            for y in b.top..=b.waterline {
                for x in b.x0..=b.x1 {
                    if cols.iter().any(|&c| (c..c + k).contains(&x)) {
                        continue;
                    }
                    assert_eq!(calm.get(x, y), burning.get(x, y), "k={k} t={t} ({x},{y})");
                }
                changed += cols
                    .iter()
                    .filter(|&&c| calm.get(c, y) != burning.get(c, y))
                    .count();
            }
            assert!(changed > 0, "the fire shows at t={t}");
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

mod exact;
