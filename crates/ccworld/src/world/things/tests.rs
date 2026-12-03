use ccworld_term::Rgb;

use super::super::canvas::{Canvas, shade};
use super::super::fixed::{ONE, fx};
use super::super::geo::{CHURCH, HOUSES, LIGHT, LandMask, PINES, View, WHITE};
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
        (1, 10_265_484_644_702_302_697_u64),
        (2, 11_592_450_373_055_750_228_u64),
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
fn the_alarm_is_red_and_pulses_every_two_seconds() {
    for k in [1, 2] {
        let (bright, best) = added(k, true, 0);
        assert!(u16::from(best.r) > 2 * u16::from(best.g), "k {k}: {best:?}");
        let (dim, _) = added(k, true, ONE);
        assert!(dim > 0 && dim < bright, "k {k}: {dim} vs {bright}");
        assert_eq!(added(k, true, 2 * ONE), (bright, best));
        let (calm, _) = added(k, false, 0);
        assert_ne!(calm, bright);
    }
}

#[test]
fn the_alarm_glass_is_red_at_every_phase_and_dimmer_when_dim() {
    let (base, view, lamp) = painted(2);
    let (lw, lh) = super::lantern_size(&view);
    let glass = |t| {
        let mut lit = base.clone();
        paint_lamp(&mut lit, &view, lamp, true, t);
        let top = lamp.1 - lh / 2;
        let mut sum = 0_u32;
        for dx in -lw..=lw {
            for dy in 0..lh {
                let p = lit.get(lamp.0 + dx, top + dy).unwrap_or_default();
                assert!(u16::from(p.r) > 2 * u16::from(p.g), "t {t}: {p:?}");
                sum += u32::from(p.r) + u32::from(p.g) + u32::from(p.b);
            }
        }
        sum
    };
    let (bright, dim, mid) = (glass(0), glass(ONE), glass(ONE / 2));
    assert!(dim < mid && mid < bright, "{dim} {mid} {bright}");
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
