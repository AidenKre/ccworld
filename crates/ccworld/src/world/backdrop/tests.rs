//! Tests of the backdrop: where the sky ends, that the sea is blue, that the swell drifts east
//! by the amount promised, and that every painter is a pure function of its inputs.

use std::collections::BTreeSet;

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
        // One sea step apart: the sky and the glints hold between steps.
        let (a, b, again) = (scene(&view, 0), scene(&view, fx(4)), scene(&view, 0));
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
    assert_eq!(c.checksum(), 896_030_081_733_239_305);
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

#[test]
fn the_counts_at_272_by_160_pixels_are_the_art_s_and_a_fine_view_keeps_its_own() {
    let coarse = View::sized(136, 40);
    assert_eq!((star_count(&coarse), swell_count(&coarse)), (60, 600));
    assert_eq!(coarse, View::new(1));
    let fine = View::new(2);
    assert_eq!((star_count(&fine), swell_count(&fine)), (240, 1580));
}

#[test]
fn a_wider_picture_has_stars_and_streaks_in_proportion() {
    // 408 x 160 pixels: 1.5 times as wide, as tall.
    let wide = View::sized(204, 40);
    assert_eq!((wide.w, wide.h), (408, 160));
    assert_eq!((star_count(&wide), swell_count(&wide)), (90, 900));
    // 544 x 320 pixels: twice as wide and as tall; the sea rows grow with the height.
    let big = View::sized(272, 80);
    assert_eq!(star_count(&big), 120);
    assert_eq!(swell_count(&big), 600 * 544 * 282 / (272 * 122));
}

/// Every streak of `v` before any is thinned.
fn all_streaks(v: &View) -> Vec<(i32, i32)> {
    let mut rng = Rng::new(SWELL_SEED);
    (0..swell_count(v))
        .map(|_| {
            let row = rng.range(v.hz + 2, v.bottom);
            let left = rng.range(0, v.w);
            rng.range(3, 9);
            rng.below(100);
            (left, row)
        })
        .collect()
}

#[test]
fn a_picture_within_the_full_density_area_keeps_every_streak() {
    for (cols, rows) in [(136, 40), (272, 80), (540, 160)] {
        let v = View::sized(cols, rows);
        assert!(full_density_box(&v).is_none(), "{cols}x{rows}");
        let kept: Vec<_> = streaks(&v, 0).map(|(_, s)| s.at).collect();
        assert_eq!(kept, all_streaks(&v), "{cols}x{rows}");
    }
}

#[test]
fn the_full_density_box_is_centred_with_the_full_area_and_the_pictures_shape() {
    let v = View::sized(800, 240);
    let Some((x0, y0, x1, y1)) = full_density_box(&v) else {
        panic!("a picture past the full-density area has a box");
    };
    assert!(
        (x0 - (v.w - x1)).abs() <= 1 && (y0 - (v.h - y1)).abs() <= 1,
        "centred"
    );
    let area = i64::from(x1 - x0) * i64::from(y1 - y0);
    let want = i64::try_from(FULL_DENSITY_CELLS * CELL_PIXELS).unwrap_or(0);
    assert!((want - area).abs() * 100 < want, "{area} pixels for {want}");
    let (bw, bh) = (i64::from(x1 - x0), i64::from(y1 - y0));
    assert!((bw * i64::from(v.h) - bh * i64::from(v.w)).abs() < 2 * i64::from(v.w.max(v.h)));
}

#[test]
fn past_the_full_density_area_the_far_streaks_are_thinned_and_the_near_ones_are_not() {
    let v = View::sized(800, 240);
    let (x0, y0, x1, y1) = full_density_box(&v).unwrap_or_default();
    let inside = |&(x, y): &(i32, i32)| (x0..x1).contains(&x) && (y0..y1).contains(&y);
    let all = all_streaks(&v);
    let kept: Vec<_> = streaks(&v, 0).map(|(_, s)| s.at).collect();
    let (in_all, in_kept) = (
        all.iter().filter(|p| inside(p)).count(),
        kept.iter().filter(|p| inside(p)).count(),
    );
    assert!(in_all > 100, "{in_all}");
    assert_eq!(in_kept, in_all, "the full-density box loses nothing");
    let (out_all, out_kept) = (all.len() - in_all, kept.len() - in_kept);
    assert!(out_kept < out_all, "{out_kept} of {out_all}");
    // The odds are the square of the full area over the picture's: 86,400 of 192,000 cells.
    assert!(
        (out_kept * 192_000 * 192_000).abs_diff(out_all * 86_400 * 86_400) * 10
            < out_all * 192_000 * 192_000,
        "{out_kept} of {out_all}"
    );
    assert!(kept.len() < all.len());
}

#[test]
fn a_streak_outside_the_box_is_thinned_by_its_number_whatever_the_drift() {
    let v = View::sized(800, 240);
    let (x0, y0, x1, y1) = full_density_box(&v).unwrap_or_default();
    let outside = |x: i32, y: i32| !((x0..x1).contains(&x) && (y0..y1).contains(&y));
    let kept = |drift| streaks(&v, drift).map(|(i, _)| i).collect::<BTreeSet<_>>();
    let (a, b) = (kept(0), kept(77));
    let mut compared = 0;
    for (i, (left, row)) in all_streaks(&v).into_iter().enumerate() {
        let i = u32::try_from(i).unwrap_or(0);
        if outside(left, row) && outside((left + 77).rem_euclid(v.w), row) {
            compared += 1;
            assert_eq!(a.contains(&i), b.contains(&i), "streak {i}");
        }
    }
    assert!(compared > 1000, "{compared} streaks compared");
    assert_ne!(a, b, "streaks crossing the box change");
}

#[test]
fn the_aurora_holds_one_more_step_for_each_width_past_the_full_density_width() {
    let hold = |cols| aurora_hold(&View::sized(cols, 40));
    assert_eq!((hold(136), hold(540), hold(1080)), (1, 1, 1));
    assert_eq!((hold(1081), hold(2000), hold(2160)), (2, 2, 2));
    assert_eq!((hold(2161), hold(3000)), (3, 3));
}

/// The sky of `v` at `t` seconds, row by row.
fn sky_at(v: &View, t: i32) -> Vec<Rgb> {
    let c = scene(v, fx(t));
    (0..v.hz)
        .flat_map(|y| (0..v.w).map(move |x| (x, y)))
        .map(|(x, y)| at(&c, x, y))
        .collect()
}

#[test]
fn a_sky_held_for_two_steps_repaints_the_aurora_every_eighth_second() {
    let wide = View::sized(1100, 40);
    assert_eq!(aurora_hold(&wide), 2);
    assert_eq!(sky_at(&wide, 4), sky_at(&wide, 0));
    assert_eq!(sky_at(&wide, 12), sky_at(&wide, 8));
    assert_ne!(sky_at(&wide, 8), sky_at(&wide, 0));
    let narrow = View::sized(136, 40);
    assert_ne!(sky_at(&narrow, 4), sky_at(&narrow, 0));
}

#[test]
fn the_glints_on_the_sea_are_held_with_the_aurora() {
    // The row under the horizon holds the glints and no swell, which starts two rows down.
    let first_sea_row = |v: &View, t: i32| -> Vec<Rgb> {
        let c = scene(v, fx(t));
        (0..v.w).map(|x| at(&c, x, v.hz + 1)).collect()
    };
    let wide = View::sized(1100, 40);
    assert_eq!(first_sea_row(&wide, 4), first_sea_row(&wide, 0));
    assert_ne!(first_sea_row(&wide, 8), first_sea_row(&wide, 0));
    let narrow = View::sized(136, 40);
    assert_ne!(first_sea_row(&narrow, 4), first_sea_row(&narrow, 0));
}
