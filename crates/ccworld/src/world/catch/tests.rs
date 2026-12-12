use std::collections::HashSet;

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::effects::ShipFx;
use super::super::extent::Rect;
use super::super::fixed::{CLOCK_WRAP_MS, Fx, fx};
use super::super::fleet_draw::{DrawnShip, ShipDraw};
use super::super::geo::{View, land};
use super::super::ship::{Rig, Sails, ShipLook};
use super::{
    CatchAt, FISH, FISH_TICKS, GULL, GULL_STEP_TICKS, GULLS, HEAVY_FISH_TICKS, SHOW_TICKS,
    TURN_TICKS, fish, gulls, paint_catch, paint_fish, paint_gulls, place, tick,
};

const BLACK: Rgb = Rgb::new(0, 0, 0);
type Dot = (i32, i32, Rgb, u16);

/// A ship's box on open sea in the south-west of the picture.
fn at_sea() -> DrawnShip {
    DrawnShip {
        x0: 140,
        top: 230,
        x1: 180,
        waterline: 270,
        spot: (160, 267),
        body: Rect {
            x0: 140,
            y0: 230,
            x1: 180,
            y1: 270,
        },
        bare: Rect {
            x0: 140,
            y0: 230,
            x1: 180,
            y1: 270,
        },
    }
}

/// The scene time of `ms` milliseconds.
fn at_ms(ms: i32) -> Fx {
    ms * 256 / 1000
}

fn at<'a>(drawn: &'a DrawnShip, dories: &'a [(i32, i32)], level: u8) -> CatchAt<'a> {
    CatchAt {
        drawn,
        dories,
        key: 7,
        level,
    }
}

fn fish_dots(view: &View, c: &CatchAt, t: Fx) -> Vec<Dot> {
    let mut out = Vec::new();
    fish(view, c, t, &mut |x, y, col, a| out.push((x, y, col, a)));
    out
}

fn gull_dots(view: &View, c: &CatchAt, t: Fx) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    gulls(view, c, t, &mut |x, y| out.push((x, y)));
    out
}

/// The number of 8-connected groups of lit pixels on a black canvas.
fn clusters(c: &Canvas) -> usize {
    let lit: HashSet<(i32, i32)> = (0..c.height())
        .flat_map(|y| (0..c.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| c.get(x, y) != Some(BLACK))
        .collect();
    let mut seen = HashSet::new();
    let mut groups = 0;
    for &start in &lit {
        if !seen.insert(start) {
            continue;
        }
        groups += 1;
        let mut stack = vec![start];
        while let Some((x, y)) = stack.pop() {
            for (nx, ny) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy))) {
                if lit.contains(&(nx, ny)) && seen.insert((nx, ny)) {
                    stack.push((nx, ny));
                }
            }
        }
    }
    groups
}

fn canvas(view: &View) -> Canvas {
    Canvas::new(view.w, view.h)
}

fn gulls_on_black(view: &View, level: u8, t: Fx) -> Canvas {
    let drawn = at_sea();
    let mut c = canvas(view);
    paint_gulls(&mut c, view, &at(&drawn, &[], level), t);
    c
}

#[test]
fn level_zero_changes_nothing() {
    let view = View::new(2);
    let drawn = at_sea();
    let dories = [(60, 235)];
    for ms in (0..20_000).step_by(200) {
        let mut c = canvas(&view);
        let zero = at(&drawn, &dories, 0);
        paint_fish(&mut c, &view, &zero, at_ms(ms));
        paint_gulls(&mut c, &view, &zero, at_ms(ms));
        assert!(c.pixels().iter().all(|p| *p == BLACK), "{ms}");
    }
}

#[test]
fn levels_one_two_and_three_draw_one_two_and_four_gulls() {
    let view = View::new(2);
    let counts: Vec<usize> = (0..=3)
        .map(|level| clusters(&gulls_on_black(&view, level, 0)))
        .collect();
    assert_eq!(counts, [0, 1, 2, 4]);
    assert_eq!(GULLS, [0, 1, 2, 4]);
    assert_eq!(FISH, [0, 1, 3, 6]);
    let heavier = clusters(&gulls_on_black(&view, 9, 0));
    assert_eq!(heavier, 4, "more than three counts as three");
}

#[test]
fn the_gull_flaps_between_the_art_shape_and_a_flat_line() {
    let rows = |view: &View, ms: i32| {
        let drawn = at_sea();
        let dots = gull_dots(view, &at(&drawn, &[], 1), at_ms(ms));
        let mut ys: Vec<i32> = dots.iter().map(|d| d.1).collect();
        ys.sort_unstable();
        ys.dedup();
        (dots.len(), ys.len())
    };
    let fine = View::new(2);
    assert_eq!(rows(&fine, 0), (5, 2));
    assert_eq!(rows(&fine, 1_600), (5, 1));
    assert_eq!(rows(&fine, 3_200), (5, 2));
    assert_eq!(rows(&fine, 4_800), (5, 1));
    assert_eq!(rows(&fine, 6_400), (5, 2));
    let coarse = View::new(1);
    assert_eq!(rows(&coarse, 0), (3, 2));
    assert_eq!(rows(&coarse, 1_600), (3, 1));
}

#[test]
fn the_gulls_come_back_after_eight_seconds_and_move_after_two() {
    let view = View::new(2);
    let sum = |ms: i32| gulls_on_black(&view, 3, at_ms(ms)).checksum();
    assert_eq!(sum(0), sum(8_000));
    assert_eq!(sum(5_000), sum(13_000));
    assert_ne!(sum(0), sum(2_000));
}

#[test]
fn a_gull_starts_on_its_circle_right_of_the_mast_and_turns_to_the_lower_right() {
    let view = View::new(2);
    let drawn = at_sea();
    let (cx, cy) = (160, 230 - view.len(fx(6), 1));
    let across = view.len(fx(10), 4);
    let at_start = gull_dots(&view, &at(&drawn, &[], 1), 0);
    assert!(at_start.contains(&(cx + across, cy)), "{at_start:?}");
    let two_s = gull_dots(&view, &at(&drawn, &[], 1), at_ms(2_000));
    assert!(two_s.contains(&(cx + 3, cy + 3)), "{two_s:?}");
}

#[test]
fn a_gull_is_left_of_the_mast_and_below_its_circle_centre_at_four_seconds() {
    let view = View::new(2);
    let drawn = at_sea();
    let dots = gull_dots(&view, &at(&drawn, &[], 1), at_ms(4_000));
    assert_eq!(
        dots,
        [(150, 226), (151, 225), (152, 226), (153, 225), (154, 226)]
    );
}

#[test]
fn several_gulls_are_spread_round_the_circle_with_wider_rings() {
    let view = View::new(2);
    let drawn = at_sea();
    let dots = gull_dots(&view, &at(&drawn, &[], 2), 0);
    let (cx, cy) = (160, 230 - view.len(fx(6), 1));
    let (first, second) = (view.len(fx(10), 4), view.len(fx(13), 4));
    assert!(dots.contains(&(cx + first, cy)), "{dots:?}");
    assert!(dots.contains(&(cx - second, cy)), "{dots:?}");
}

#[test]
fn the_tick_follows_the_frames_of_the_main_loop() {
    assert_eq!((tick(0), tick(50), tick(51), tick(256)), (0, 0, 1, 5));
    assert_eq!(tick(-5), 0);
}

#[test]
fn every_period_divides_the_scene_clock() {
    for ticks in [
        TURN_TICKS,
        GULL_STEP_TICKS,
        FISH_TICKS,
        HEAVY_FISH_TICKS,
        SHOW_TICKS,
    ] {
        assert_eq!(CLOCK_WRAP_MS % (ticks * 200), 0, "{ticks}");
    }
    assert_eq!(TURN_TICKS % GULL_STEP_TICKS, 0);
    const { assert!(SHOW_TICKS < HEAVY_FISH_TICKS) };
}

fn silver(dots: &[Dot]) -> Vec<(i32, i32)> {
    dots.iter()
        .filter(|d| d.2 == GULL && d.3 == 256)
        .map(|d| (d.0, d.1))
        .collect()
}

/// How many silver pixels each of the first `ticks` ticks shows.
fn silver_per_tick(view: &View, c: &CatchAt, ticks: i32) -> Vec<usize> {
    (0..ticks)
        .map(|n| silver(&fish_dots(view, c, at_ms(n * 200))).len())
        .collect()
}

#[test]
fn each_fish_slot_shows_one_flick_of_four_bright_pixels_in_one_cycle() {
    let view = View::new(2);
    let drawn = at_sea();
    let per_tick = silver_per_tick(&view, &at(&drawn, &[], 2), 40);
    assert_eq!(per_tick.iter().sum::<usize>(), 3 * 4);
    assert_eq!(per_tick.iter().filter(|n| **n > 0).count(), 3);
    let one = silver_per_tick(&view, &at(&drawn, &[], 1), 40);
    assert_eq!(one.iter().sum::<usize>(), 4);
    assert_eq!(one.iter().filter(|n| **n > 0).count(), 1);
}

#[test]
fn the_heaviest_catch_has_six_slots_that_repeat_twice_as_often() {
    let view = View::new(2);
    let drawn = at_sea();
    let per_tick = silver_per_tick(&view, &at(&drawn, &[], 3), 40);
    assert_eq!(per_tick.iter().sum::<usize>(), 6 * 2 * 4);
}

#[test]
fn a_fish_flicks_up_and_back_into_the_water_in_the_gull_white() {
    let view = View::new(2);
    let drawn = at_sea();
    let c = at(&drawn, &[], 1);
    let steps: Vec<Vec<Dot>> = (0..40)
        .map(|n| fish_dots(&view, &c, at_ms(n * 200)))
        .filter(|d| !d.is_empty())
        .collect();
    let arc = [(140, 271), (141, 270), (142, 270), (143, 271)];
    let want: Vec<Dot> = arc.iter().map(|&(x, y)| (x, y, GULL, 256)).collect();
    assert_eq!(steps, [want]);
    assert_eq!(GULL, Rgb::new(236, 238, 242));
}

#[test]
fn paint_fish_lights_the_arc_on_the_canvas_and_nothing_else() {
    let view = View::new(2);
    let drawn = at_sea();
    let c = at(&drawn, &[], 1);
    let shown = (0..40)
        .map(|n| at_ms(n * 200))
        .find(|&t| !fish_dots(&view, &c, t).is_empty());
    let mut canvas = canvas(&view);
    paint_fish(&mut canvas, &view, &c, shown.unwrap_or_default());
    let lit: Vec<(i32, i32)> = (0..view.h)
        .flat_map(|y| (0..view.w).map(move |x| (x, y)))
        .filter(|&(x, y)| canvas.get(x, y) == Some(GULL))
        .collect();
    assert_eq!(lit, [(141, 270), (142, 270), (140, 271), (143, 271)]);
    assert_eq!(clusters(&canvas), 1);
}

#[test]
fn a_fish_rises_by_a_dory_at_its_spot_and_on_the_water_otherwise() {
    let view = View::new(2);
    let drawn = at_sea();
    let dories = [(250, 240), (300, 255), (310, 250)];
    let by = at(&drawn, &dories, 1);
    let alone = at(&drawn, &[], 1);
    let spots = |c: &CatchAt| -> Vec<(i32, i32)> {
        [0, 2, 4, 6, 1, 0x100, 0x1234_5679, 0xfff0_0101, 0x00a0_5001]
            .iter()
            .map(|&h| place(&view, c, h))
            .collect()
    };
    assert_eq!(
        spots(&by),
        [
            (249, 246),
            (299, 261),
            (309, 256),
            (249, 246),
            (129, 271),
            (309, 256),
            (144, 277),
            (130, 271),
            (156, 281)
        ]
    );
    assert_eq!(
        spots(&alone),
        [
            (129, 271),
            (129, 271),
            (129, 271),
            (129, 271),
            (129, 271),
            (130, 271),
            (144, 277),
            (130, 271),
            (156, 281)
        ]
    );
}

#[test]
fn fish_by_the_dories_rise_within_six_pixels_of_one() {
    let view = View::new(2);
    let drawn = at_sea();
    let dories = [(250, 240), (300, 255)];
    let near = |x: i32, y: i32| {
        dories
            .iter()
            .any(|d| (x - d.0).abs() <= 6 && (y - d.1).abs() <= 6)
    };
    let c = at(&drawn, &dories, 2);
    let mut by_dory = 0;
    for n in 0..80 {
        for (x, y) in silver(&fish_dots(&view, &c, at_ms(n * 200))) {
            by_dory += usize::from(near(x, y));
        }
    }
    assert!(by_dory > 0, "some fish are by a dory");
    let none = at(&drawn, &[], 2);
    for n in 0..80 {
        for (x, y) in silver(&fish_dots(&view, &none, at_ms(n * 200))) {
            assert!(!near(x, y));
        }
    }
}

#[test]
fn fish_without_dories_stay_on_the_water_near_the_hull() {
    let view = View::new(2);
    let drawn = at_sea();
    let reach = view.len(fx(30), 6);
    let c = at(&drawn, &[], 3);
    let mut seen = 0;
    for n in 0..200 {
        for (x, y) in silver(&fish_dots(&view, &c, at_ms(n * 200))) {
            seen += 1;
            assert!((x - 160).abs() <= reach + 6, "x {x}");
            assert!(
                y > drawn.waterline - 6 && y <= drawn.waterline + reach / 2 + 2,
                "y {y}"
            );
        }
    }
    assert!(seen > 0);
}

#[test]
fn a_ship_ringed_by_land_draws_no_fish() {
    let view = View::new(2);
    let reach = view.len(fx(30), 6);
    let on_land = |x: i32, y: i32| {
        let (wx, wy) = view.to_world(x, y);
        land(wx, wy).is_some()
    };
    let centre = (view.hz + 2..view.bottom - 2)
        .flat_map(|y| (reach + 8..view.w - reach - 8).map(move |x| (x, y)))
        .find(|&(x, y)| {
            (-reach - 8..=reach + 8).all(|dx| (0..=reach / 2 + 2).all(|dy| on_land(x + dx, y + dy)))
        });
    assert!(centre.is_some(), "the island holds a pool of land");
    let (x, y) = centre.unwrap_or_default();
    let drawn = DrawnShip {
        x0: x - 20,
        top: y - 40,
        x1: x + 20,
        waterline: y,
        spot: (x, y),
        body: Rect {
            x0: x - 20,
            y0: y - 40,
            x1: x + 20,
            y1: y,
        },
        bare: Rect {
            x0: x - 20,
            y0: y - 40,
            x1: x + 20,
            y1: y,
        },
    };
    let c = at(&drawn, &[], 3);
    for n in 0..400 {
        assert_eq!(fish_dots(&view, &c, at_ms(n * 200)).len(), 0);
    }
}

#[test]
fn fish_are_never_drawn_off_the_sea_rows() {
    let view = View::new(2);
    let mut drawn = at_sea();
    drawn.waterline = view.bottom + 40;
    let c = at(&drawn, &[], 3);
    for n in 0..200 {
        assert_eq!(fish_dots(&view, &c, at_ms(n * 200)).len(), 0);
    }
}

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
