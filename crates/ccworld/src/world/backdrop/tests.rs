//! Tests of the backdrop: where the sky ends, that the sea is blue, that the swell drifts east
//! by the amount promised, and that every painter is a pure function of its inputs.

use ccworld_term::Rgb;

use super::*;
use crate::world::fixed::{ONE, fx};
use crate::world::geo::{LandMask, View};

/// A canvas the size of `view`, painted with sky and sea at `t`.
fn scene(view: &View, t: Fx) -> Canvas {
    let mut c = Canvas::new(view.w, view.h);
    paint_sky_and_sea(&mut c, view, t);
    c
}

/// Perceived brightness, in thousandths of a channel step.
fn luma(p: Rgb) -> u32 {
    299 * u32::from(p.r) + 587 * u32::from(p.g) + 114 * u32::from(p.b)
}

fn at(c: &Canvas, x: i32, y: i32) -> Rgb {
    c.get(x, y).unwrap_or_default()
}

#[test]
fn every_sky_row_is_darker_than_snow() {
    for k in 1..=2 {
        let view = View::new(k);
        let c = scene(&view, 0);
        for y in 0..view.hz {
            for x in 0..view.w {
                assert!(
                    luma(at(&c, x, y)) < luma(SNOW),
                    "k={k} ({x},{y}) {:?}",
                    at(&c, x, y)
                );
            }
        }
    }
}

#[test]
fn the_sea_is_blue_dominant_and_the_horizon_row_above_it_is_not_sea() {
    for k in 1..=2 {
        let view = View::new(k);
        let c = scene(&view, 0);
        let (mut blue, mut total) = (0, 0);
        for y in view.hz..=view.bottom {
            for x in 0..view.w {
                let p = at(&c, x, y);
                total += 1;
                blue += i32::from(p.b > p.r);
            }
        }
        assert!(blue * 100 >= total * 95, "k={k}: {blue} of {total}");
        let p = at(&c, view.w / 2, view.hz + 40 * k);
        assert!(p.b > p.r && p.b > p.g, "k={k}: {p:?}");
        let above = at(&c, view.w / 2, view.hz - 1);
        let sea_top = at(&c, view.w / 2, view.hz);
        assert_ne!(above, sea_top, "k={k}");
        assert!(sea_top.b > sea_top.r, "k={k}");
    }
}

#[test]
fn the_top_of_the_sky_is_the_gradient_and_the_top_bar_rows_hold_no_aurora() {
    let view = View::new(1);
    let c = scene(&view, 0);
    assert_eq!(at(&c, view.w / 2, 1), Rgb::new(4, 7, 21));
    for k in 1..=2 {
        let view = View::new(k);
        let (a, b) = (scene(&view, 0), scene(&view, fx(37)));
        for y in 0..BAR_ROWS * k {
            for x in 0..view.w {
                assert_eq!(at(&a, x, y), at(&b, x, y), "k={k} ({x},{y}) moves with t");
                assert!(
                    luma(at(&a, x, y)) < 100_000,
                    "k={k} ({x},{y}) is not dark sky"
                );
            }
        }
    }
}

#[test]
fn the_aurora_is_green_over_the_sky_band() {
    let view = View::new(1);
    let c = scene(&view, 0);
    let greenest = (0..view.w)
        .flat_map(|x| (BAR_ROWS..view.hz).map(move |y| (x, y)))
        .map(|(x, y)| at(&c, x, y))
        .filter(|p| i32::from(p.g) > i32::from(p.r) + 25 && p.g > p.b)
        .count();
    assert!(greenest > 50, "only {greenest} green pixels");
}

#[test]
fn the_moon_is_a_crescent_with_its_bite_on_the_right() {
    for k in 1..=2 {
        let view = View::new(k);
        let c = scene(&view, 0);
        let moon = Rgb::new(238, 236, 216);
        assert_eq!(at(&c, 226 * k - 3 * k, 10 * k), moon, "k={k}");
        assert_ne!(at(&c, 226 * k + 3 * k, 10 * k + k), moon, "k={k}");
    }
}

#[test]
fn painting_is_pure_and_t_moves_only_the_aurora_and_the_swell() {
    for k in 1..=2 {
        let view = View::new(k);
        let (a, b, again) = (scene(&view, 0), scene(&view, ONE), scene(&view, 0));
        assert_eq!(a, again, "k={k}");
        let differing = a
            .pixels()
            .iter()
            .zip(b.pixels())
            .filter(|(p, q)| p != q)
            .count();
        let total = a.pixels().len();
        assert!(differing > 0, "k={k}");
        assert!(
            differing * 100 <= total * 15,
            "k={k}: {differing} of {total}"
        );
        for y in (0..BAR_ROWS * k)
            .chain([view.hz])
            .chain(view.bottom + 1..view.h)
        {
            for x in 0..view.w {
                assert_eq!(at(&a, x, y), at(&b, x, y), "k={k} ({x},{y})");
            }
        }
    }
}

/// The sum of red over the swell-only rows (below the glints), per column.
fn profile(c: &Canvas, view: &View) -> Vec<i64> {
    (0..view.w)
        .map(|x| {
            (view.hz + 50 * view.k..view.bottom - 2)
                .map(|y| i64::from(at(c, x, y).r))
                .sum()
        })
        .collect()
}

/// The shift in `0..=max` that makes `later` best match `earlier` moved east.
fn best_shift(earlier: &[i64], later: &[i64], max: usize) -> usize {
    let n = earlier.len();
    let cost = |s: usize| -> i64 {
        (0..n)
            .map(|x| (later[(x + s) % n] - earlier[x]).abs())
            .sum()
    };
    (0..=max).min_by_key(|&s| cost(s)).unwrap_or(0)
}

#[test]
fn the_swell_drifts_east_k_pixels_every_three_seconds() {
    for k in 1..=2 {
        let view = View::new(k);
        let p0 = profile(&scene(&view, 0), &view);
        let shift_at = |secs: i32| {
            let later = profile(&scene(&view, fx(secs)), &view);
            best_shift(&p0, &later, 12 * usize::try_from(k).unwrap_or(1))
        };
        let k = usize::try_from(k).unwrap_or(1);
        assert_eq!(shift_at(1), 0, "k={k}: not yet a pixel");
        assert_eq!(shift_at(3), k, "k={k}");
        assert_eq!(shift_at(4), k, "k={k}: one sea step");
        assert_eq!(shift_at(12), 4 * k, "k={k}");
    }
}

#[test]
fn a_four_second_step_moves_the_aurora_as_little_as_a_second_did_in_the_art() {
    // How far the sky's colours move in one 4 s sea step, summed over the sky and over twelve
    // steps spread across the aurora's cycle. At the art's speed a 1 s step moved them 502246
    // at k = 1 and 1911902 at k = 2, and a 4 s step 1155712 and 4632602.
    let shift = |k: i32| -> u64 {
        let view = View::new(k);
        (0..12)
            .map(|j| {
                let start = 137 * j;
                let (a, b) = (scene(&view, fx(start)), scene(&view, fx(start + 4)));
                (0..view.hz)
                    .flat_map(|y| (0..view.w).map(move |x| (x, y)))
                    .map(|(x, y)| {
                        let (p, q) = (at(&a, x, y), at(&b, x, y));
                        u64::from(p.r.abs_diff(q.r))
                            + u64::from(p.g.abs_diff(q.g))
                            + u64::from(p.b.abs_diff(q.b))
                    })
                    .sum::<u64>()
            })
            .sum()
    };
    for (k, art_second) in [(1, 502_246), (2, 1_911_902)] {
        let moved = shift(k);
        assert!(moved * 10 <= art_second * 11, "k={k}: {moved}");
        assert!(
            moved * 2 >= art_second,
            "k={k}: {moved}, the aurora still moves"
        );
    }
}

#[test]
fn skerries_and_ice_touch_only_sea_and_are_pure() {
    for k in 1..=2 {
        let view = View::new(k);
        let mask = LandMask::new(&view);
        let base = scene(&view, 0);
        let (mut a, mut b) = (base.clone(), base.clone());
        paint_skerries(&mut a, &view, &mask);
        paint_skerries(&mut b, &view, &mask);
        assert_eq!(a, b, "k={k}");
        let mut changed = 0;
        for y in 0..view.h {
            for x in 0..view.w {
                if at(&a, x, y) != at(&base, x, y) {
                    changed += 1;
                    assert!(!mask.is_land(x, y), "k={k} ({x},{y}) is land");
                    assert!(
                        view.on_sea_row(y - 3) || view.on_sea_row(y + 3),
                        "k={k} ({x},{y})"
                    );
                }
            }
        }
        assert!(changed > 100, "k={k}: only {changed} pixels");
    }
}

#[test]
fn skerries_skip_a_mask_that_is_all_land() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let mut sea_only = scene(&view, 0);
    let before = sea_only.clone();
    let mut tiny = View::new(1);
    tiny.w = 1;
    // A view whose every skerry falls off the sea rows draws nothing.
    tiny.hz = 1000;
    paint_skerries(&mut sea_only, &tiny, &mask);
    assert_eq!(sea_only, before);
}

#[test]
fn checksums_are_pinned() {
    let sums: Vec<u64> = (1..=2)
        .map(|k| scene(&View::new(k), 0).checksum())
        .collect();
    assert_eq!(sums, [5_605_384_426_540_539_038, 8_784_414_839_795_811_526]);
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let mut c = scene(&view, 0);
    paint_skerries(&mut c, &view, &mask);
    assert_eq!(c.checksum(), 17_955_240_508_428_600_499);
}

#[test]
fn the_sky_and_sea_at_a_later_step_are_pinned() {
    let sums: Vec<u64> = (1..=2)
        .map(|k| scene(&View::new(k), fx(1_000)).checksum())
        .collect();
    assert_eq!(
        sums,
        [11_599_333_538_619_960_685, 2_133_114_647_760_551_774]
    );
}
