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

/// How many rows the sprite of `boxed()` stands above its deck: what the flames are a share of.
fn rise(view: &View) -> i32 {
    deck(view) - 100
}

#[test]
fn three_flames_stand_a_quarter_a_half_and_three_quarters_along_the_box() {
    for k in [1, 2] {
        let view = View::new(k);
        let base = deck(&view);
        // A cluster's feet reach `k + 1` to the side, and the tongue there is `k / 2` wide
        // each way; bent tips add up to `k + tall / 12` more.
        let foot = k + 1 + k / 2;
        let bent = foot + k + rise(&view) * 64 / 100 / 12;
        let mut widest = 0;
        for ms in [0, 200, 400, 600, 800] {
            let c = fire(k, 5_000, at_ms(ms));
            for x in flame_xs() {
                assert_eq!(c.get(x, base), Some(FLAME[0]), "k={k} x={x}");
                assert_eq!(c.get(x, base + 1).map(flaming), Some(false));
                // The feet stand upright: the outermost flame at the deck is `foot` out.
                assert_eq!(c.get(x + foot, base).map(flaming), Some(true), "k={k}");
                assert_eq!(c.get(x - foot, base).map(flaming), Some(true), "k={k}");
                assert_eq!(c.get(x + foot + 1, base).map(flaming), Some(false), "k={k}");
                assert_eq!(c.get(x - foot - 1, base).map(flaming), Some(false), "k={k}");
            }
            assert_eq!(c.get(130, base), Some(BLACK));
            let near = |x: i32| flame_xs().iter().any(|&f| (x - f).abs() <= bent);
            for y in 0..150 {
                for x in 0..150 {
                    let p = c.get(x, y).unwrap_or_default();
                    assert!(!flaming(p) || near(x), "k={k}: flame at ({x},{y})");
                    if flaming(p) {
                        let off = flame_xs().iter().map(|f| (x - f).abs()).min();
                        widest = widest.max(off.unwrap_or(0));
                    }
                }
            }
        }
        assert!(widest > foot, "k={k}: the tips bend out past the feet");
    }
}

#[test]
fn the_flames_climb_the_sails_but_leave_bare_sail_between_the_clusters() {
    for k in [1, 2] {
        let view = View::new(k);
        let (base, up) = (deck(&view), rise(&view));
        for n in 0..20 {
            let c = fire(k, OLD_MS, at_ms(n * 200));
            // Every cluster reaches at least a third of the way to the masthead and none
            // reaches three quarters.
            for x in flame_xs() {
                let top = flame_top(&c, k, x).unwrap_or(base);
                assert!(
                    top <= base - up * 40 / 100 + 1,
                    "k={k} n={n} x={x} top {top}"
                );
                assert!(top > base - up * 3 / 4, "k={k} n={n} x={x} top {top}");
            }
            // Half way up the tallest, the columns between the clusters are free of flame.
            for y in (base - up / 2)..=(base - up / 4) {
                for x in [130, 150] {
                    assert!(
                        !flaming(c.get(x, y).unwrap_or_default()),
                        "k={k} n={n} ({x},{y})"
                    );
                }
            }
        }
    }
}

#[test]
fn a_tongue_of_flame_is_gold_at_the_heart_and_red_at_the_edge_and_tip() {
    let view = View::new(2);
    let mut c = canvas(&view, BLACK);
    flame(&mut c, (50, 80), (2, 9), 2);
    // Rows from the foot up: 5 wide for 2 rows, 3 wide for 4, then the 1 pixel tip for 3
    // rows. The lower third stands upright; the tip leans one pixel right.
    let row = |c: &Canvas, y: i32| -> Vec<i32> {
        (40..60).filter(|&x| c.get(x, y) != Some(BLACK)).collect()
    };
    for y in 79..=80 {
        assert_eq!(row(&c, y), [48, 49, 50, 51, 52], "y={y}");
    }
    for y in 75..=78 {
        assert_eq!(row(&c, y), [49, 50, 51], "y={y}");
    }
    for y in 72..=74 {
        assert_eq!(row(&c, y), [51], "y={y}");
    }
    assert!(row(&c, 71).is_empty() && row(&c, 81).is_empty());
    assert_eq!(c.get(50, 80), Some(FLAME[0]));
    assert_eq!(
        c.get(52, 80),
        Some(FLAME[1]),
        "the outside is a tier cooler"
    );
    assert_eq!(c.get(51, 80), Some(FLAME[0]));
    assert_eq!(c.get(50, 79), Some(FLAME[0]), "gold to the second row");
    assert_eq!(c.get(50, 78), Some(FLAME[1]));
    assert_eq!(c.get(50, 77), Some(FLAME[1]), "the body");
    assert_eq!(c.get(49, 77), Some(FLAME[2]), "the edge");
    assert_eq!(c.get(50, 75), Some(FLAME[1]));
    assert_eq!(c.get(51, 75), Some(FLAME[2]));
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
fn a_tall_tongue_narrows_fast_and_trails_off_to_a_thin_tip() {
    let view = View::new(2);
    let mut c = canvas(&view, BLACK);
    flame(&mut c, (50, 80), (3, 20), 0);
    let width = |y: i32| (30..70).filter(|&x| c.get(x, y) != Some(BLACK)).count();
    let widths: Vec<usize> = (61..=80).rev().map(width).collect();
    assert_eq!(
        widths,
        [7, 7, 7, 5, 5, 5, 5, 5, 3, 3, 3, 3, 3, 3, 3, 1, 1, 1, 1, 1]
    );
    assert_eq!(width(60), 0);
    // A leaning tongue keeps its lower third where it stands.
    let mut bent = canvas(&view, BLACK);
    flame(&mut bent, (50, 80), (3, 20), 3);
    for y in 74..=80 {
        for x in 30..70 {
            assert_eq!(c.get(x, y), bent.get(x, y), "({x},{y})");
        }
    }
    assert_eq!(bent.get(52, 61), Some(FLAME[2]), "the tip is two out");
    assert_eq!(bent.get(50, 61), Some(BLACK));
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
        counts
            .iter()
            .all(|&n| (COUNTS[1].0..=COUNTS[1].1).contains(&n)),
        "{counts:?}"
    );
    assert!(counts.iter().min() < counts.iter().max(), "{counts:?}");
    let fine: Vec<usize> = (0..20)
        .map(|n| flames(&fire(1, 5_000, at_ms(n * 200))))
        .collect();
    assert!(
        fine.iter()
            .all(|&n| (COUNTS[0].0..=COUNTS[0].1).contains(&n)),
        "{fine:?}"
    );
}

/// The least and most flame pixels a full fire shows at any of its 20 ticks, at k = 1 and
/// k = 2: measured at 158 to 200 and 224 to 281, with a margin of about 5 per cent. The least
/// is far above the six tongues of three clusters, so a cluster that draws nothing fails.
const COUNTS: [(usize, usize); 2] = [(150, 210), (215, 290)];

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
                    let per_cent = 40 + 8 * mid + 4 * rolled;
                    let tall = (rise(&view) * per_cent * grown / 25_600).max(2);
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
    let ticks: Vec<Canvas> = (0..10).map(|n| fire(2, 5_000, at_ms(n * 200))).collect();
    // Where no flame, spark or puff ever lands in the ten ticks, a pixel keeps its colour:
    // the light does not shimmer, so only the flames' own cells are rewritten. The upright
    // feet of the flames are steady too, and are not light.
    let mut steady = Vec::new();
    for y in 0..150 {
        for x in 0..150 {
            let first = ticks[0].get(x, y).unwrap_or_default();
            if first != BLACK && !flaming(first) && ticks.iter().all(|c| c.get(x, y) == Some(first))
            {
                steady.push((x, y, first));
            }
        }
    }
    assert!(steady.len() > 150, "{} steady lit pixels", steady.len());
    // They are warm, and not bright: a dim orange added to the dark.
    for &(x, y, p) in &steady {
        assert!(p.r > p.g && p.g > p.b && p.r < 150, "({x},{y}) {p:?}");
    }
    // The light climbs the sails: lit pixels stand well above the deck.
    assert!(steady.iter().any(|&(_, y, _)| y < base - rise(&view) / 3));
    let reach = view.len(fx(7), 3);
    assert_eq!(
        ticks[0].get(140, 150 - rise(&view) - reach - 40),
        Some(BLACK)
    );
    assert_eq!(
        ticks[0].get(250, base - 5),
        Some(BLACK),
        "none far to the side"
    );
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
