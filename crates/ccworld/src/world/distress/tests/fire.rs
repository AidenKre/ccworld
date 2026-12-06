//! Exact tests of the flames, sparks, smoke and firelight of the fire.

use super::*;

fn flame_xs() -> [i32; 3] {
    [120, 140, 160]
}

/// Whether `p` is one of the three flame colours.
fn flaming(p: Rgb) -> bool {
    FLAME.contains(&p)
}

/// How many pixels of `c` are flame-coloured.
fn flames(c: &Canvas) -> usize {
    c.pixels().iter().filter(|p| flaming(**p)).count()
}

/// The deck row the flames of `boxed()` stand on.
fn deck(view: &View) -> i32 {
    150 - view.len(fx(7), 3)
}

#[test]
fn three_flames_stand_a_quarter_a_half_and_three_quarters_along_the_box() {
    for k in [1, 2] {
        let view = View::new(k);
        let base = deck(&view);
        let c = fire(k, 5_000, 0);
        for x in flame_xs() {
            assert_eq!(c.get(x, base), Some(FLAME[0]), "k={k} x={x}");
            assert_eq!(c.get(x, base + 1).map(flaming), Some(false));
        }
        assert_eq!(c.get(130, base), Some(BLACK));
        let near = |x: i32| flame_xs().iter().any(|&f| (x - f).abs() <= 4 * k);
        for y in 0..150 {
            for x in 0..150 {
                let p = c.get(x, y).unwrap_or_default();
                assert!(!flaming(p) || near(x), "k={k}: flame at ({x},{y})");
            }
        }
    }
}

#[test]
fn a_tongue_of_flame_is_gold_at_the_heart_and_red_at_the_edge_and_tip() {
    let view = View::new(2);
    let mut c = canvas(&view, BLACK);
    flame(&mut c, (50, 80), (2, 9), 2);
    // Rows from the foot up: 5 wide for 3 rows, 3 wide for 2, 3 wide leaning right for 2,
    // then the 1 pixel tip for 2 rows.
    let row = |c: &Canvas, y: i32| -> Vec<i32> {
        (40..60).filter(|&x| c.get(x, y) != Some(BLACK)).collect()
    };
    for y in 78..=80 {
        assert_eq!(row(&c, y), [48, 49, 50, 51, 52], "y={y}");
    }
    assert_eq!(row(&c, 77), [49, 50, 51]);
    assert_eq!(row(&c, 76), [49, 50, 51]);
    assert_eq!(row(&c, 75), [50, 51, 52]);
    assert_eq!(row(&c, 74), [50, 51, 52]);
    assert_eq!(row(&c, 73), [51]);
    assert_eq!(row(&c, 72), [51]);
    assert!(row(&c, 71).is_empty() && row(&c, 81).is_empty());
    assert_eq!(c.get(50, 80), Some(FLAME[0]));
    assert_eq!(
        c.get(52, 80),
        Some(FLAME[1]),
        "the outside is a tier cooler"
    );
    assert_eq!(c.get(50, 77), Some(FLAME[1]), "the body");
    assert_eq!(c.get(49, 77), Some(FLAME[2]), "the edge");
    assert_eq!(c.get(51, 75), Some(FLAME[1]));
    assert_eq!(c.get(52, 75), Some(FLAME[2]));
    assert_eq!(c.get(51, 72), Some(FLAME[2]), "the tip is red");
    let mut left = canvas(&view, BLACK);
    flame(&mut left, (50, 80), (1, 4), -2);
    assert_eq!(left.get(49, 77), Some(FLAME[2]), "the tip leans left");
    assert_eq!(left.get(50, 77), Some(BLACK));
    assert_eq!(lean(0, 2), -2);
    assert_eq!(lean(1, 2), 0);
    assert_eq!(lean(5, 1), 1);
}

#[test]
fn the_flames_change_every_step_and_repeat_every_four_seconds() {
    assert_eq!(STEP_MS * STEPS, 4_000);
    // The times a 5 fps clock hands over, each rounded down to 1/256 s on the way.
    let ticks: Vec<Canvas> = (0..=20).map(|n| fire(2, 5_000, at_ms(n * 200))).collect();
    for (n, pair) in ticks.windows(2).enumerate() {
        assert!(pair[0] != pair[1], "tick {n} and the next are the same");
    }
    assert_eq!(ticks[0], ticks[20]);
    // A step is taken to the nearest tick, so a time just short of a tick is that tick.
    let shape = |c: &Canvas| -> Vec<bool> { c.pixels().iter().map(|p| flaming(*p)).collect() };
    assert_eq!(shape(&fire(2, 5_000, at_ms(90))), shape(&ticks[0]));
    assert_eq!(shape(&fire(2, 5_000, at_ms(110))), shape(&ticks[1]));
    assert_eq!(shape(&fire(2, 5_000, at_ms(290))), shape(&ticks[1]));
    assert_eq!(shape(&fire(2, 5_000, at_ms(310))), shape(&ticks[2]));
    let counts: Vec<usize> = ticks.iter().map(flames).collect();
    assert!(
        counts.iter().all(|&n| (COUNTS.0..=COUNTS.1).contains(&n)),
        "{counts:?}"
    );
    assert!(counts.iter().min() < counts.iter().max(), "{counts:?}");
}

/// The least and most flame pixels a full fire at k = 2 shows at any tick.
const COUNTS: (usize, usize) = (0, 1000);

/// The topmost row holding a flame pixel within `4 * k` columns of `x`.
fn flame_top(c: &Canvas, k: i32, x: i32) -> Option<i32> {
    (0..150).find(|&y| (x - 4 * k..=x + 4 * k).any(|px| flaming(c.get(px, y).unwrap_or_default())))
}

#[test]
fn the_main_tongue_is_as_high_as_the_written_rule_says() {
    for k in [1, 2] {
        let view = View::new(k);
        let base = deck(&view);
        for error_ms in [
            FIRE_FROM_MS,
            FIRE_FROM_MS + 400,
            FIRE_FROM_MS + 1_000,
            OLD_MS,
        ] {
            let caught = (error_ms - FIRE_FROM_MS).min(CATCH_MS);
            let grown = 96 + i32::try_from(caught * 160 / CATCH_MS).unwrap_or(0);
            for n in [0, 1, 2, 7, 13] {
                let c = fire(k, error_ms, at_ms(n * 200));
                for (i, x) in flame_xs().into_iter().enumerate() {
                    let point = i32::try_from(i).unwrap_or(0) + 1;
                    let roll = hash2(7, point, i32::midpoint(n, point % 2));
                    let mid = i32::from(point == 2);
                    let rolled = i32::try_from(roll % 5).unwrap_or(0);
                    let tall = (k * (4 + mid + rolled) * grown / 512).max(2);
                    assert_eq!(
                        flame_top(&c, k, x),
                        Some(base - tall + 1),
                        "k={k} error {error_ms} step {n} point {point}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_fire_that_has_just_caught_is_small_and_grows_for_a_second_and_a_half() {
    for k in [1, 2] {
        let sizes: Vec<usize> = [
            FIRE_FROM_MS,
            FIRE_FROM_MS + CATCH_MS / 2,
            FIRE_FROM_MS + CATCH_MS,
        ]
        .map(|ms| flames(&fire(k, ms, 0)))
        .to_vec();
        assert!(
            sizes[0] > 0 && sizes[0] <= sizes[1] && sizes[1] < sizes[2],
            "k={k} {sizes:?}"
        );
        assert_eq!(fire(k, FIRE_FROM_MS + CATCH_MS, 0), fire(k, OLD_MS, 0));
        assert_ne!(
            fire(k, FIRE_FROM_MS + CATCH_MS - 200, 0),
            fire(k, OLD_MS, 0)
        );
    }
}

#[test]
fn firelight_falls_on_what_stands_round_a_flame_and_is_steady() {
    let view = View::new(2);
    let base = deck(&view);
    let c = fire(2, 5_000, 0);
    let beside = c.get(140 + 5, base - 3).unwrap_or_default();
    assert!(beside.r > 15 && beside.r > 2 * beside.b, "{beside:?}");
    let reach = view.len(fx(7), 3);
    assert_eq!(
        c.get(140, base - 3 - reach - 12),
        Some(BLACK),
        "no light far above"
    );
    // The light at a point no flame, spark or puff crosses is the same at every tick: only
    // the flames move, so the cells round them are not rewritten.
    let light = |ms: i32| {
        fire(2, 5_000, at_ms(ms))
            .get(140 - 3, base + 2)
            .unwrap_or_default()
    };
    let levels: Vec<Rgb> = (0..10).map(|n| light(n * 200)).collect();
    assert!(levels.iter().all(|l| *l == levels[0]), "{levels:?}");
    assert!(levels[0].r > 0 && levels[0].r < 110, "{levels:?}");
}

/// The pixels a puff of smoke `ms` into its life lights on black, scanned row by row, and the
/// strength of the first.
fn puff(ms: u64) -> (Vec<(i32, i32)>, u32) {
    let view = View::new(2);
    let mut c = canvas(&view, BLACK);
    smoke(&mut c, &view, (100, 100), ms);
    let at: Vec<(i32, i32)> = (0..view.h)
        .flat_map(|y| (0..view.w).map(move |x| (x, y)))
        .filter(|&(x, y)| c.get(x, y) != Some(BLACK))
        .collect();
    let strength = at
        .first()
        .map_or(0, |&(x, y)| sum(c.get(x, y).unwrap_or_default()));
    (at, strength)
}

#[test]
fn a_puff_of_smoke_rises_drifts_downwind_spreads_and_thins() {
    let view = View::new(2);
    let (rise, drift) = (view.len(fx(16), 5), view.len(fx(6), 2));
    assert!(puff(0).0.is_empty(), "a puff fades in from nothing");
    let (young, young_strength) = puff(500);
    let (old, old_strength) = puff(3_000);
    let (dying, dying_strength) = puff(3_900);
    // An eighth of the way, age 32 of 256: a 2 by 2 dot, `drift * age / 256` right and
    // `rise * age / 256` up.
    let (dx, dy) = (drift * 32 / 256, rise * 32 / 256);
    let (x, y) = (100 + dx, 100 - dy);
    assert_eq!(young, [(x, y - 1), (x + 1, y - 1), (x, y), (x + 1, y)]);
    // Three quarters of the way, age 192: 2 * (256 + 384) / 256 = 5 wide, less its corners.
    assert_eq!(old.len(), 21);
    let (x, y) = (100 + drift * 192 / 256, 100 - rise * 192 / 256);
    assert_eq!(old.first(), Some(&(x + 1, y - 4)));
    assert!(
        old.iter()
            .all(|&(px, py)| (x..=x + 4).contains(&px) && (y - 4..=y).contains(&py)),
        "{old:?}"
    );
    assert!(young_strength > old_strength && old_strength > dying_strength);
    assert!(dying_strength > 0);
    assert!(
        old.len() > young.len() && dying.len() >= old.len(),
        "it spreads"
    );
    assert!(
        puff(SMOKE_MS + 500) == puff(500),
        "the next puff follows the same path"
    );
    let p = {
        let mut c = canvas(&view, BLACK);
        smoke(&mut c, &view, (100, 100), 500);
        c.get(100 + drift * 32 / 256, 100 - rise * 32 / 256)
            .unwrap_or_default()
    };
    assert!(p.b > p.r && p.r > 0, "smoke is cold grey: {p:?}");
}

#[test]
fn a_spark_climbs_from_the_flame_and_cools_as_it_goes() {
    let view = View::new(2);
    let spark_at = |step: i32, seed: u32| {
        let mut c = canvas(&view, BLACK);
        spark(&mut c, 2, (100, 100), seed, step);
        let at: Vec<(i32, i32)> = (0..view.h)
            .flat_map(|y| (0..view.w).map(move |x| (x, y)))
            .filter(|&(x, y)| c.get(x, y) != Some(BLACK))
            .collect();
        let colour = at.first().map(|&(x, y)| c.get(x, y).unwrap_or_default());
        (at, colour.unwrap_or_default())
    };
    // Seed 0: it drifts one step left and begins its life at age 0.
    let (at, young) = spark_at(0, 0);
    assert_eq!(at, [(98, 98)]);
    assert_eq!(spark_at(1, 0).0, [(99, 94)]);
    assert_eq!(spark_at(2, 0).0, [(100, 90)]);
    let (at, old) = spark_at(4, 0);
    assert_eq!(at, [(102, 82)]);
    assert!(
        old.g < young.g,
        "the old spark is red, the young one orange"
    );
    assert!(sum(young) > sum(old));
    assert_eq!(
        spark_at(5, 0),
        spark_at(0, 0),
        "a spark's life is five steps"
    );
    assert_eq!(
        spark_at(0, 3).0,
        spark_at(3, 0).0,
        "the seed sets where in its life it is"
    );
    let mut other = canvas(&view, BLACK);
    spark(&mut other, 1, (100, 100), 0x300, 0);
    assert_ne!(other.get(102, 99), Some(BLACK), "the seed sets the drift");
}
