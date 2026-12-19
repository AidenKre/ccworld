//! Tests of the glow tables: the light is the same as working each pixel out, whether its
//! table is built, found, past the size kept or past the number kept.

use ccworld_term::Rgb;

use super::super::fixed::{HALF, ONE, div, fx, hypot, mul, round};
use super::{Alpha, Canvas};

/// `Canvas::glow` as it was written before the tables: every pixel worked out.
fn glow_by_pixel(c: &mut Canvas, at: (i32, i32), colour: Rgb, radius: i32, a: Alpha) {
    let reach = fx(radius.max(0)).saturating_add(HALF);
    let span = |at: i32, size: i32| {
        let lo = (-i64::from(radius)).max(-i64::from(at));
        let hi = i64::from(radius).min(i64::from(size) - 1 - i64::from(at));
        lo..=hi
    };
    for dy in span(at.1, c.h) {
        for dx in span(at.0, c.w) {
            let (dx, dy) = (
                i32::try_from(dx).unwrap_or(0),
                i32::try_from(dy).unwrap_or(0),
            );
            let dist = hypot(fx(dx), fx(dy));
            if dist > fx(radius) {
                continue;
            }
            let falloff = ONE - div(dist, reach);
            let strength = round(mul(fx(i32::from(a)), mul(falloff, falloff)));
            let strength = Alpha::try_from(strength).unwrap_or(0);
            c.add(at.0 + dx, at.1 + dy, colour, strength);
        }
    }
}

/// A canvas with a pattern in it, so that added light has something to add to.
fn backdrop() -> Canvas {
    let mut c = Canvas::new(48, 40);
    for y in 0..40 {
        for x in 0..48 {
            let v = u8::try_from((x * 5 + y * 3) % 200).unwrap_or(0);
            c.set(x, y, Rgb::new(v, v / 2, 255 - v));
        }
    }
    c
}

fn same_light(at: (i32, i32), radius: i32, a: Alpha) {
    let (mut got, mut want) = (backdrop(), backdrop());
    let colour = Rgb::new(255, 200, 90);
    got.glow(at, colour, radius, a);
    glow_by_pixel(&mut want, at, colour, radius, a);
    assert_eq!(got, want, "{at:?} radius {radius} strength {a}");
}

#[test]
fn glow_equals_working_out_every_pixel_for_each_radius_strength_and_place() {
    for radius in [-2, 0, 1, 2, 3, 4, 6, 16, 17, 40] {
        for a in [0, 1, 77, 128, 141, 256, 300] {
            for at in [(20, 20), (0, 0), (47, 39), (-3, 10), (46, 2), (200, 20)] {
                same_light(at, radius, a);
            }
        }
    }
}

#[test]
fn a_table_asked_for_again_gives_the_same_light() {
    for _ in 0..3 {
        same_light((20, 20), 3, 141);
    }
}

#[test]
fn glow_stays_right_after_the_tables_kept_are_all_in_use() {
    for a in 1..=40 {
        same_light((20, 20), 4, a);
    }
    same_light((20, 20), 4, 141);
    same_light((20, 20), 5, 100);
}
