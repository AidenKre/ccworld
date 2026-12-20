//! Tests of the drifting snow: how many flakes, where they may be, how they move, and that
//! what is kept between frames changes nothing.

use super::*;

mod asleep;

#[test]
fn a_whole_paint_marks_both_places_when_one_of_two_overlapping_flakes_moves() {
    let view = view();
    let mut snow = Snowfall::new(&view, Snow::Normal);
    let still = Flake {
        x0: 8,
        y0: 0,
        land: i32::MAX,
        alpha: 128,
        carry: 0,
        depth: 0,
        ..snow.flakes[0]
    };
    snow.flakes = vec![still, still];
    let mut canvas = Canvas::new(view.w, view.h);
    canvas.track();
    canvas.take_changes().unwrap();
    let mut log = Vec::new();
    snow.paint_sparse(&mut canvas, 0, &mut log);
    let (_, y, _) = log[0];
    assert_eq!(log.len(), 2);
    let overlapped = canvas.get(8, y);
    let seen = canvas.take_changes();
    for (x, y, was) in log.drain(..).rev() {
        canvas.set_untracked(x, y, was);
    }
    snow.flakes[1].x0 = 32;
    snow.paint_sparse(&mut canvas, 0, &mut log);
    let row = usize::try_from(y / 4).unwrap();
    let changes = canvas.changes(seen).unwrap();
    assert!(changes.block(row, 1));
    assert!(!changes.block(row, 2));
    assert!(changes.block(row, 4));
    let single = crate::world::canvas::mix(Rgb::default(), DEPTHS[0].colour, 128);
    assert_eq!(canvas.get(8, y), Some(single));
    assert_eq!(canvas.get(32, y), Some(single));
    assert_ne!(overlapped, Some(single));
}

#[test]
fn a_stationary_flake_blends_over_a_newly_painted_pixel() {
    let view = view();
    let mut snow = Snowfall::new(&view, Snow::Normal);
    snow.flakes.truncate(1);
    snow.flakes[0].land = i32::MAX;
    snow.flakes[0].alpha = 128;
    let mut canvas = Canvas::new(view.w, view.h);
    canvas.track();
    let mut log = Vec::new();
    snow.paint_sparse(&mut canvas, 0, &mut log);
    let (col, row, _) = log[0];
    let frosted = canvas.get(col, row);
    let seen = canvas.take_changes();
    for (x, y, was) in log.drain(..).rev() {
        canvas.set_untracked(x, y, was);
    }
    let hull = Rgb::new(80, 40, 20);
    canvas.set(col, row, hull);
    snow.paint_sparse(&mut canvas, 0, &mut log);
    let depth = &DEPTHS[usize::from(snow.flakes[0].depth)];
    let painted = crate::world::canvas::mix(hull, depth.colour, snow.flakes[0].seen.alpha);
    assert_ne!(frosted, Some(painted));
    assert_eq!(canvas.get(col, row), Some(painted));
    assert_eq!(log.first(), Some(&(col, row, hull)));
    assert!(canvas.changes(seen).unwrap().block(
        usize::try_from(row / 4).unwrap(),
        usize::try_from(col / 8).unwrap(),
    ));
}

/// The view of a 136 x 40 window: 272 x 160 pixels.
fn view() -> View {
    View::sized(136, 40)
}

/// Every flake in the air at `t_ms`.
fn at(snow: &mut Snowfall, t_ms: u64) -> Vec<Drawn> {
    let mut all = Vec::new();
    snow.each(t_ms, |f| all.push(f));
    all
}

/// The near flakes at `t_ms`: they never land, so they keep their order.
fn near(snow: &mut Snowfall, t_ms: u64) -> Vec<Drawn> {
    at(snow, t_ms).into_iter().filter(|f| f.tall).collect()
}

#[test]
fn each_level_has_its_flakes_by_area_and_no_more_than_its_most() {
    let counts = |v: &View| Snow::ALL.map(|s| s.count(v));
    assert_eq!(counts(&view()), [0, 485, 1400, 2910, 4000]);
    assert_eq!(counts(&View::sized(204, 40)), [0, 727, 2100, 4365, 6000]);
    assert_eq!(counts(&View::sized(2000, 600)), [0, 1100, 3300, 6600, 7800]);
    let words = Snow::ALL.map(Snow::word);
    assert_eq!(words, ["off", "light", "normal", "heavy", "extra"]);
}

#[test]
fn a_word_names_its_snow_and_nothing_else_does() {
    for snow in Snow::ALL {
        assert_eq!(Snow::from_word(snow.word()), Some(snow));
    }
    for word in ["", "medium", "today", "Normal", "extra heavy", "heavy "] {
        assert_eq!(Snow::from_word(word), None, "{word:?}");
    }
    assert_eq!(Snow::default(), Snow::Normal);
}

#[test]
fn no_snow_paints_nothing() {
    let mut snow = Snowfall::new(&view(), Snow::Off);
    assert_eq!(at(&mut snow, 12_300), Vec::new());
}

#[test]
fn flakes_stay_below_the_top_rows_and_inside_the_picture() {
    let view = view();
    let mut snow = Snowfall::new(&view, Snow::Normal);
    for i in 0..200 {
        for f in at(&mut snow, i * 700) {
            assert!((0..view.w).contains(&f.x), "{f:?}");
            assert!((4..view.bottom).contains(&f.y), "{f:?}");
            assert!(f.alpha <= 256);
        }
    }
}

#[test]
fn most_flakes_are_far_and_faint_and_few_near_and_tall() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    let depth = |d: u8| snow.flakes.iter().filter(|f| f.depth == d).count();
    let (far, middle, close) = (depth(0), depth(1), depth(2));
    assert_eq!(far + middle + close, 1400);
    assert!((970..1070).contains(&far), "{far}");
    assert!((300..400).contains(&middle), "{middle}");
    assert!((60..120).contains(&close), "{close}");
    assert!(snow.flakes.windows(2).all(|w| w[0].depth <= w[1].depth));
    let shown = at(&mut snow, 5_000);
    assert!(shown.iter().filter(|f| f.tall).all(|f| f.alpha == 256));
    assert!(
        shown
            .iter()
            .all(|f| f.tall == (f.colour == DEPTHS[2].colour))
    );
    // The columns are dealt evenly: every eighth of the picture has its share of the 1,400 (175).
    let mut eighths = [0; 8];
    for f in &snow.flakes {
        eighths[usize::try_from(f.x0 * 8 / 272).unwrap()] += 1;
    }
    assert!(
        eighths.iter().all(|n| (159..193).contains(n)),
        "{eighths:?}"
    );
}

#[test]
fn a_flake_but_a_near_one_fades_out_where_it_meets_the_sea() {
    let view = view();
    let mut snow = Snowfall::new(&view, Snow::Normal);
    let flakes = snow.flakes.len();
    let mut in_air = 0;
    let mut faded = 0;
    for i in 0..100 {
        let shown = at(&mut snow, i * 900);
        in_air += shown.len();
        for f in shown.iter().filter(|f| !f.tall) {
            let full = if f.colour == DEPTHS[0].colour {
                100
            } else {
                180
            };
            faded += usize::from(f.alpha < full);
            assert!(f.y < view.bottom, "{f:?}");
        }
    }
    // Landed flakes are not drawn: about 7 in 10 of each fall is.
    let share = in_air * 100 / (flakes * 100);
    assert!((65..82).contains(&share), "{share}");
    assert!(faded > 1_000, "{faded}");
}

#[test]
fn a_picture_holds_for_a_tenth_of_a_second_and_then_moves() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    let first = at(&mut snow, 20_000);
    assert_eq!(at(&mut snow, 20_099), first);
    assert_ne!(at(&mut snow, 20_100), first);
}

#[test]
fn a_near_flake_moves_at_most_two_pixels_from_one_frame_to_the_next() {
    let view = view();
    let mut snow = Snowfall::new(&view, Snow::Normal);
    let mut last = near(&mut snow, 0);
    let (mut steps, mut largest) = ([0u32; 3], 0);
    for i in 1..600 {
        let now = near(&mut snow, i * 100);
        for (a, b) in last.iter().zip(&now) {
            let dx = (a.x - b.x)
                .rem_euclid(view.w)
                .min((b.x - a.x).rem_euclid(view.w));
            if b.y < a.y {
                continue;
            }
            assert!(b.y - a.y <= 1, "{a:?} {b:?}");
            largest = largest.max(dx);
            steps[usize::try_from(dx.min(2)).unwrap()] += 1;
        }
        last = now;
    }
    assert!(largest <= 2, "{largest}");
    assert!(steps[2] * 200 < steps[0] + steps[1], "{steps:?}");
    assert!(steps[1] * 20 > steps[0], "the wind moves them: {steps:?}");
}

#[test]
fn what_is_kept_between_frames_changes_nothing() {
    let view = view();
    let mut worn = Snowfall::new(&view, Snow::Normal);
    let tenths = (0..40).map(|i| 30_000 + i * 100);
    let fifths = (0..40).map(|i| 34_000 + i * 200);
    let jumps = [90_000, 90_700, 1_000, 900, 0, 4_300_000_000, 100];
    for t in tenths.chain(fifths).chain(jumps) {
        let fresh = at(&mut Snowfall::new(&view, Snow::Normal), t);
        assert_eq!(at(&mut worn, t), fresh, "t {t}");
    }
}

#[test]
fn any_instant_is_valid_and_the_clock_wraps() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    for t in [0, 99, 1 << 32, (1 << 40) - 1, u64::MAX] {
        assert!(at(&mut snow, t).len() > 900, "t {t}");
    }
    assert_eq!(at(&mut snow, (1 << 40) + 4_000), at(&mut snow, 4_000));
}

#[test]
fn painting_blends_each_flake_and_the_pixel_below_a_near_one() {
    let view = view();
    let black = Canvas::new(view.w, view.h);
    let mut painted = black.clone();
    Snowfall::new(&view, Snow::Normal).paint(&mut painted, 8_000);
    let mut want = black;
    for f in at(&mut Snowfall::new(&view, Snow::Normal), 8_000) {
        want.blend(f.x, f.y, f.colour, f.alpha);
        if f.tall {
            want.blend(f.x, f.y + 1, f.colour, f.alpha);
        }
    }
    assert_eq!(painted.checksum(), want.checksum());
}

#[test]
fn a_flake_is_64_bytes_so_the_heaviest_snow_stays_under_half_a_megabyte() {
    assert!(size_of::<Flake>() <= 64, "{}", size_of::<Flake>());
    assert!(size_of::<Flake>() * 7_800 < 512 * 1024);
}

#[test]
fn only_the_levels_with_a_second_layer_ask_for_frames_between_ticks() {
    let fast = Snow::ALL.map(Snow::is_fast);
    assert_eq!(fast, [false, false, true, true, true]);
}

#[test]
fn a_logged_paint_is_a_paint_and_the_log_undoes_it() {
    let view = view();
    let mut canvas = Canvas::new(view.w, view.h);
    canvas.rect((0, 0), (view.w - 1, view.h - 1), Rgb::new(30, 60, 90), 256);
    let before = canvas.clone();
    let mut plain = canvas.clone();
    Snowfall::new(&view, Snow::Normal).paint(&mut plain, 4_300);
    let mut log = Vec::new();
    Snowfall::new(&view, Snow::Normal).paint_logged(&mut canvas, 4_300, &mut log);
    assert_eq!(canvas, plain, "the same picture as an unlogged paint");
    assert_ne!(canvas, before);
    for &(x, y, was) in log.iter().rev() {
        canvas.set(x, y, was);
    }
    assert_eq!(canvas, before, "walking the log back restores every pixel");
}

/// The flakes of the normal snow of `view` and how many of them the snow holds.
fn flake_counts(view: &View) -> (u64, usize) {
    (
        Snow::Normal.count(view),
        Snowfall::new(view, Snow::Normal).flakes.len(),
    )
}

#[test]
fn a_picture_of_272_by_160_pixels_has_the_art_s_flakes() {
    assert_eq!(flake_counts(&view()), (1400, 1400));
}

#[test]
fn a_picture_one_and_a_half_times_as_wide_has_one_and_a_half_times_the_flakes() {
    let wide = View::sized(204, 40);
    assert_eq!((wide.w, wide.h), (408, 160));
    assert_eq!(flake_counts(&wide), (2100, 2100));
}

#[test]
fn flakes_follow_the_area() {
    assert_eq!(flake_counts(&View::sized(160, 40)).0, 1647);
    assert_eq!(flake_counts(&View::sized(272, 80)), (3300, 3300));
    assert_eq!(flake_counts(&View::sized(408, 120)), (3300, 3300));
    assert_eq!(flake_counts(&View::new(2)), (3300, 3300));
}

#[test]
fn a_tiny_picture_has_no_flakes() {
    let view = View::sized(1, 1);
    assert_eq!(flake_counts(&view), (0, 0));
}

#[test]
fn past_the_full_density_area_the_flakes_stop_growing() {
    // Normal's most (3,300) binds before the full-density area does, so these sizes show the
    // cap and not the clamp; the clamp is `Snow::count`'s `area.min(..)`, which only a level
    // with a higher most could reach.
    let full = (3300, 3300);
    assert_eq!(flake_counts(&View::sized(540, 160)), full);
    assert_eq!(flake_counts(&View::sized(680, 200)), full);
    assert_eq!(flake_counts(&View::sized(1000, 400)), full);
    assert_eq!(flake_counts(&View::sized(536, 160)), full);
}

/// A canvas of `view`, of one colour, with the snow of `level` at `t_ms` painted whole and
/// logged.
fn laid(snow: &mut Snowfall, t_ms: u64) -> (Canvas, Vec<(i32, i32, Rgb)>) {
    let view = view();
    let mut canvas = Canvas::new(view.w, view.h);
    canvas.rect((0, 0), (view.w - 1, view.h - 1), Rgb::new(30, 60, 90), 256);
    let mut log = Vec::new();
    snow.paint_logged(&mut canvas, t_ms, &mut log);
    (canvas, log)
}

#[test]
fn a_repaint_gives_the_picture_of_a_paint_and_a_log_that_undoes_it() {
    for level in [Snow::Normal, Snow::Heavy, Snow::ExtraHeavy] {
        let mut snow = Snowfall::new(&view(), level);
        let (mut canvas, mut log) = laid(&mut snow, 4_000);
        let bare = {
            let mut c = canvas.clone();
            for &(x, y, was) in log.iter().rev() {
                c.set(x, y, was);
            }
            c
        };
        let mut moved = 0;
        for t in [4_100, 4_200, 4_500, 9_000] {
            assert!(snow.repaint_logged(&mut canvas, t, &mut log, &mut |_, _| moved += 1));
            let mut plain = bare.clone();
            Snowfall::new(&view(), level).paint(&mut plain, t);
            assert_eq!(canvas, plain, "{level:?} at {t}");
            let mut undone = canvas.clone();
            for &(x, y, was) in log.iter().rev() {
                undone.set(x, y, was);
            }
            assert_eq!(undone, bare, "{level:?} at {t}: the log takes the snow off");
        }
        assert!(moved > 0);
    }
}

#[test]
fn a_repaint_tells_every_pixel_that_changed_and_few_besides() {
    let mut snow = Snowfall::new(&view(), Snow::Heavy);
    let (mut canvas, mut log) = laid(&mut snow, 4_000);
    let before = canvas.clone();
    let mut moved = Vec::new();
    snow.repaint_logged(&mut canvas, 4_100, &mut log, &mut |x, y| moved.push((x, y)));
    let w = usize::try_from(canvas.width()).unwrap();
    let changed = (0..canvas.pixels().len())
        .filter(|&i| before.pixels()[i] != canvas.pixels()[i])
        .map(|i| (i32::try_from(i % w).unwrap(), i32::try_from(i / w).unwrap()))
        .collect::<Vec<_>>();
    assert_ne!(changed, []);
    for p in &changed {
        assert!(moved.contains(p), "{p:?} changed unsaid");
    }
    let flakes = snow.flakes.len();
    assert!(moved.len() < flakes, "{} of {flakes}", moved.len());
}

#[test]
fn a_repaint_at_the_same_moment_moves_nothing() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    let (mut canvas, mut log) = laid(&mut snow, 4_000);
    let (before, kept) = (canvas.clone(), log.clone());
    assert!(
        snow.repaint_logged(&mut canvas, 4_000, &mut log, &mut |x, y| {
            panic!("{x},{y} moved")
        })
    );
    assert_eq!((canvas, log), (before, kept));
}

#[test]
fn a_repaint_waits_for_a_logged_paint_and_an_unlogged_one_forgets_it() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    let mut canvas = Canvas::new(view().w, view().h);
    let mut log = Vec::new();
    assert!(!snow.repaint_logged(&mut canvas, 4_000, &mut log, &mut |_, _| {}));
    assert_eq!(
        (canvas.clone(), log.len()),
        (Canvas::new(view().w, view().h), 0)
    );
    laid(&mut snow, 4_000);
    snow.paint(&mut canvas, 4_100);
    assert!(!snow.repaint_logged(&mut canvas, 4_200, &mut log, &mut |_, _| {}));
}

#[test]
fn a_picture_too_big_for_a_seen_is_never_repainted() {
    let wide = View::sized(40_000, 8);
    let mut snow = Snowfall::new(&wide, Snow::Light);
    let mut canvas = Canvas::new(wide.w, wide.h);
    let mut log = Vec::new();
    snow.paint_logged(&mut canvas, 4_000, &mut log);
    assert!(!snow.repaint_logged(&mut canvas, 4_100, &mut log, &mut |_, _| {}));
}

#[test]
fn a_walk_plans_the_wind_for_every_instant_its_flakes_ask_about() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    for t in [0, 60_000, 60_100, 60_200, 1 << 39] {
        snow.walk(t, |_, _| {});
        let mut asked = 0;
        for f in snow.flakes.iter().filter(|f| f.frame == snow.walked) {
            for step in f.step - 1..=f.step + 1 {
                let reached = step * ONE / i64::from(f.instants);
                let t_ms = (reached - i64::from(f.y0)) * 1000 / i64::from(f.fall);
                assert!(snow.wind.planned_for(t_ms), "walk {t}: {t_ms}");
                asked += 1;
            }
        }
        assert!(asked > 300, "{asked}");
    }
}
