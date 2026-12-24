use ccworld_term::Rgb;

use super::super::canvas::{Canvas, shade};
use super::super::fixed::{ONE, fx};
use super::super::geo::{BEAM_REACH_MAX, CHURCH, HOUSES, LIGHT, LandMask, PINES, View, WHITE};
use super::{paint_lamp, paint_things};

/// A sea-blue canvas the size of the view, and the things painted on it.
fn painted(k: i32) -> (Canvas, View, (i32, i32)) {
    let view = View::new(k);
    let mask = LandMask::new(&view);
    let mut c = Canvas::new(view.w, view.h);
    let sea = Rgb::new(10, 20, 40);
    c.rect((0, 0), (view.w - 1, view.h - 1), sea, 256);
    let lamp = paint_things(&mut c, &view, &mask);
    (c, view, lamp)
}

/// The light a lamp call adds (channel increases only), summed, and the pixel that gained most.
fn added(k: i32, alarm: bool, t: i32) -> (i64, Rgb) {
    let (base, view, lamp) = painted(k);
    let mut lit = base.clone();
    paint_lamp(&mut lit, &view, lamp, alarm, t);
    let mut sum = 0;
    let mut best = (0, Rgb::default());
    for (a, b) in base.pixels().iter().zip(lit.pixels()) {
        let gain = |after: u8, before: u8| i64::from(after.saturating_sub(before));
        let d = gain(b.r, a.r) + gain(b.g, a.g) + gain(b.b, a.b);
        sum += d;
        if d > best.0 {
            best = (d, *b);
        }
    }
    (sum, best.1)
}

#[test]
fn the_lamp_sits_above_the_tower_at_both_sizes_and_never_moves() {
    for k in [1, 2] {
        let (_, view, lamp) = painted(k);
        let (x, y) = view.to_screen(LIGHT.0, LIGHT.1);
        let want = (x, y - view.len(fx(37), 1));
        assert_eq!(lamp.0, want.0);
        assert!(
            (lamp.1 - want.1).abs() <= 2 * k,
            "k {k}: {lamp:?} vs {want:?}"
        );
        assert!(lamp.1 < want.1, "the lantern is above the tower top");
        assert_eq!(painted(k).2, lamp);
    }
}

#[test]
fn nothing_is_drawn_above_the_horizon() {
    for k in [1, 2] {
        let (c, view, _) = painted(k);
        let sea = Rgb::new(10, 20, 40);
        for y in 0..view.hz {
            for x in 0..view.w {
                assert_eq!(c.get(x, y), Some(sea), "k {k} at {x},{y}");
            }
        }
    }
}

#[test]
fn painting_is_pure_and_pinned() {
    let sums = [
        (1, 7_341_855_325_578_466_774_u64),
        (2, 12_529_745_390_396_060_951_u64),
    ];
    for (k, want) in sums {
        let (a, ..) = painted(k);
        assert_eq!(a, painted(k).0);
        assert_eq!(a.checksum(), want, "k {k}");
    }
}

#[test]
fn a_house_wall_shows_its_colour() {
    let home = HOUSES[0];
    let (canvas, view, _) = painted(1);
    let (x, y) = view.to_screen(home.x, home.y);
    assert_eq!(canvas.get(x + 3, y), Some(shade(WHITE, 230)));
    // The fine view's window glow reaches every wall pixel, so the wall can only be lighter.
    let (canvas, view, _) = painted(2);
    let (x, y) = view.to_screen(home.x, home.y);
    let wall = canvas
        .get(x + view.len(home.w, 4) - 1, y)
        .unwrap_or_default();
    let base = shade(WHITE, 230);
    assert!(
        wall.r >= base.r && wall.g >= base.g && wall.b >= base.b,
        "{wall:?}"
    );
}

#[test]
fn the_church_tower_stands_left_of_the_hall() {
    for k in [1, 2] {
        let (c, view, _) = painted(k);
        let (x, y) = view.to_screen(CHURCH.0, CHURCH.1);
        let th = view.len(fx(11), 5);
        let shaded = (y - th..=y)
            .filter(|row| c.get(x - 1, *row) == Some(Rgb::new(154, 160, 182)))
            .count();
        assert!(shaded >= 3, "k {k}");
    }
}

#[test]
fn a_pine_has_dark_green_needles() {
    for k in [1, 2] {
        let (c, view, _) = painted(k);
        let needles = Rgb::new(18, 50, 42);
        let found = PINES.iter().any(|p| {
            let (x, y) = view.to_screen(p.0, p.1);
            c.get(x + 1, y - 1) == Some(needles)
        });
        assert!(found, "k {k}");
    }
}

#[test]
fn the_tower_is_banded_red_and_white() {
    let (c, view, _) = painted(2);
    let (x, y) = view.to_screen(LIGHT.0, LIGHT.1);
    let tall = view.len(fx(37), 1);
    let top = y - tall;
    let band = view.len(fx(5), 2);
    let white = c.get(x, top).unwrap_or_default();
    let red = c.get(x, top + band).unwrap_or_default();
    assert!(white.g > 200 && red.g < 80, "{white:?} {red:?}");
}

#[test]
fn the_calm_lamp_is_warm() {
    for k in [1, 2] {
        let (sum, best) = added(k, false, 0);
        assert!(sum > 0);
        assert!(best.r >= best.g && best.g >= best.b, "{best:?}");
    }
}

#[test]
fn the_calm_lamp_checksum_is_pinned() {
    let (mut c, view, lamp) = painted(2);
    paint_lamp(&mut c, &view, lamp, false, 0);
    assert_eq!(c.checksum(), 16_624_236_181_274_780_102);
}

/// The canvas with the lamp lit (alarm or not) at `t`, and the same without the alarm.
fn lit_pair(k: i32, t: i32) -> (Canvas, Canvas, View, (i32, i32)) {
    let (base, view, lamp) = painted(k);
    let mut off = base.clone();
    paint_lamp(&mut off, &view, lamp, false, t);
    let mut on = base;
    paint_lamp(&mut on, &view, lamp, true, t);
    (on, off, view, lamp)
}

/// Whether the pixel `dx` right of the lamp, on its row, got red light the alarm added.
fn beam_at(k: i32, t: i32, dx: i32) -> bool {
    let (base, view, lamp) = painted(k);
    let mut on = base.clone();
    paint_lamp(&mut on, &view, lamp, true, t);
    let (a, b) = (
        base.get(lamp.0 + dx, lamp.1).unwrap_or_default(),
        on.get(lamp.0 + dx, lamp.1).unwrap_or_default(),
    );
    b.r > a.r + 10 && u16::from(b.r - a.r) > 2 * u16::from(b.g - a.g)
}

#[test]
fn the_alarm_lamp_is_bright_red_and_steady() {
    for k in [1, 2] {
        let (bright, best) = added(k, true, 0);
        assert!(u16::from(best.r) > 2 * u16::from(best.g), "k {k}: {best:?}");
        let (base, view, lamp) = painted(k);
        let (lw, lh) = super::lantern_size(&view);
        for t in [0, ONE / 2, ONE] {
            let mut lit = base.clone();
            paint_lamp(&mut lit, &view, lamp, true, t);
            let p = lit.get(lamp.0, lamp.1 - lh / 2 + 1).unwrap_or_default();
            assert!(p.r >= 250 && p.g < 80, "k {k} t {t}: {p:?} (lw {lw})");
        }
        assert!(bright > 0);
    }
}

#[test]
fn a_shaft_points_each_way_and_is_gone_a_quarter_turn_later() {
    for k in [1, 2] {
        let w = View::new(k).w;
        let dx = w / 4;
        assert!(beam_at(k, 0, dx), "k {k}: right");
        assert!(beam_at(k, 0, -dx), "k {k}: opposite");
        assert!(!beam_at(k, 2 * ONE, dx), "k {k}: quarter turn");
        assert!(!beam_at(k, 2 * ONE, -dx), "k {k}: quarter turn, left");
        assert!(beam_at(k, 4 * ONE, dx), "k {k}: half turn, other shaft");
    }
}

#[test]
fn the_beam_repeats_every_eight_seconds_and_moves_between() {
    let sum = |t| lit_pair(2, t).0.checksum();
    for t in [0, 37, ONE, 5 * ONE + 100] {
        assert_eq!(sum(t), sum(t + 8 * ONE), "t {t}");
        assert_ne!(sum(t), sum(t + ONE), "t {t}");
    }
}

#[test]
fn the_beam_holds_one_angle_for_half_a_second_then_jumps() {
    let sum = |t| lit_pair(2, t).0.checksum();
    assert_eq!(sum(0), sum(127));
    assert_ne!(sum(127), sum(128));
    assert_eq!(sum(128), sum(255));
    assert_ne!(sum(255), sum(256));
}

#[test]
fn the_beam_only_adds_light_and_stays_under_a_third_and_a_bit() {
    for k in [1, 2] {
        let (base, view, lamp) = painted(k);
        let mut on = base.clone();
        paint_lamp(&mut on, &view, lamp, true, 5 * ONE / 4);
        let (mut most, mut changed) = (0, 0);
        for y in 0..view.h {
            for x in 0..view.w {
                let (a, b) = (
                    base.get(x, y).unwrap_or_default(),
                    on.get(x, y).unwrap_or_default(),
                );
                if (x - lamp.0).abs().max((y - lamp.1).abs()) > view.len(fx(8), 4) {
                    assert!(b.r >= a.r && b.g >= a.g && b.b >= a.b, "{x},{y}");
                    most = most.max(b.r - a.r).max(b.g - a.g).max(b.b - a.b);
                    changed += i32::from(a != b);
                }
            }
        }
        assert!(most > 30, "k {k}: the beam is visible ({most})");
        assert!(most <= 89 + 1, "k {k}: {most}");
        assert!(changed > 50, "k {k}");
    }
}

#[test]
fn the_beam_is_flattened_like_the_spotlight_pool() {
    let (base, view, lamp) = painted(2);
    let reach = |t, vertical: bool| {
        let mut on = base.clone();
        paint_lamp(&mut on, &view, lamp, true, t);
        let mut far = 0;
        for y in 0..view.h {
            for x in 0..view.w {
                if on.get(x, y) != base.get(x, y) {
                    far = far.max(if vertical { y - lamp.1 } else { x - lamp.0 }.abs());
                }
            }
        }
        far
    };
    // A shaft along the picture runs 0.4 of the width; one toward us only 11/27 of that.
    let len = view.w * 2 / 5;
    assert!(reach(0, false) >= len - 4, "{}", reach(0, false));
    let tilt = reach(2 * ONE, true);
    assert!(tilt > len / 4 && tilt <= len * 11 / 27 + 6, "{tilt}");
}

#[test]
fn a_shaft_in_a_wide_picture_stops_at_the_longest_reach() {
    // 1000 cells across is 2000 pixels, whose 0.4 would be 800.
    let view = View::sized(1000, 100);
    let lamp = (view.w / 2, view.hz + 40);
    let base = Canvas::new(view.w, view.h);
    let mut on = base.clone();
    paint_lamp(&mut on, &view, lamp, true, 0);
    let far = (0..view.h)
        .flat_map(|y| (0..view.w).map(move |x| (x, y)))
        .filter(|&(x, y)| on.get(x, y) != base.get(x, y))
        .map(|(x, _)| (x - lamp.0).abs())
        .max()
        .unwrap_or(0);
    assert!(
        (BEAM_REACH_MAX - 10..=BEAM_REACH_MAX + 6).contains(&far),
        "{far}"
    );
}

#[test]
fn the_beam_work_is_bounded_by_the_cone_boxes() {
    let view = View::new(2);
    let lamp = (view.w / 2, view.hz + 40);
    let mut total = 0;
    for step in 0..32 {
        let t = step * ONE / 4;
        for (x0, y0, x1, y1) in super::beam_boxes(&view, lamp, t) {
            total += (x1 - x0 + 1) * (y1 - y0 + 1);
        }
    }
    let per_frame = total / 32;
    assert!(per_frame < view.w * view.h / 8, "{per_frame}");
}

#[test]
fn a_lamp_at_the_edge_draws_inside_the_canvas_without_panicking() {
    let view = View::new(1);
    for lamp in [
        (0, 0),
        (view.w - 1, view.h - 1),
        (-5, view.h + 5),
        (view.w, 0),
    ] {
        for step in 0..8 {
            let mut c = Canvas::new(view.w, view.h);
            paint_lamp(&mut c, &view, lamp, true, step * ONE);
        }
    }
}

#[test]
fn a_house_has_a_roof_edge_and_the_door_only_on_the_fine_view() {
    for k in [1, 2] {
        let (canvas, view, _) = painted(k);
        let home = HOUSES[0];
        let (x, y) = view.to_screen(home.x, home.y);
        let wh = view.len(fx(4), 2);
        // Window glow only ever lightens the edge.
        let edge = canvas.get(x - 1, y - wh).unwrap_or_default();
        assert!(
            edge.r >= 132 && edge.g >= 148 && edge.b >= 182,
            "k {k}: {edge:?}"
        );
        assert!(
            edge.b < 200,
            "k {k}: still the slate edge, not snow: {edge:?}"
        );
        let w = view.len(home.w, 4);
        let px = canvas.get(x + w / 2, y).unwrap_or_default();
        let dark = u16::from(px.r) + u16::from(px.g) + u16::from(px.b) < 200;
        assert_eq!(dark, k == 2, "k {k}: {px:?}");
    }
}

#[test]
fn the_fine_roof_steps_in_from_the_left_as_it_rises() {
    let (canvas, view, _) = painted(2);
    let home = HOUSES[0];
    let (x, y) = view.to_screen(home.x, home.y);
    let row = y - view.len(fx(4), 2) - 3;
    let light = |px: Option<Rgb>| px.is_some_and(|p| p.r > 200 && p.g > 200 && p.b > 200);
    assert!(
        light(canvas.get(x, row)),
        "the roof's third row starts at x"
    );
    assert!(
        !light(canvas.get(x - 1, row)),
        "and not a pixel further left"
    );
}
