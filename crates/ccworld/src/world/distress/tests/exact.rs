//! Exact-pixel tests of the fire and flare against the written rules, and the real state path.

use super::*;
use crate::world::extent::Rect;

/// A box wide enough that the three flames' glows and puffs never touch.
fn wide() -> DrawnShip {
    DrawnShip {
        x0: 20,
        top: 100,
        x1: 340,
        waterline: 150,
        spot: (180, 145),
        body: Rect {
            x0: 20,
            y0: 100,
            x1: 340,
            y1: 150,
        },
        bare: Rect {
            x0: 20,
            y0: 100,
            x1: 340,
            y1: 150,
        },
    }
}

/// The fire of `wide()` on black, for an error `error_ms` old, `ms` into the scene clock.
fn wide_fire(k: i32, error_ms: u64, ms: i32) -> Canvas {
    let view = View::new(k);
    let mut c = canvas(&view, BLACK);
    paint_fire(&mut c, &view, &wide(), 0, 7, error_ms, at_ms(ms));
    c
}

/// (error age, scene ms) of the fires pinned below: the first flames, growth, a full fire at
/// many points of the 4 s cycle, and a time a whole cycle on.
const PINNED: [(u64, i32); 9] = [
    (800, 0),
    (1_500, 130),
    (2_400, 1_000),
    (5_000, 1_650),
    (5_000, 2_900),
    (5_000, 3_999),
    (5_000, 4_000),
    (5_000, 7_300),
    (60_000, 9_990),
];

#[test]
fn the_fire_is_pinned_at_many_ages_and_times() {
    let sums: Vec<u64> = [1, 2]
        .into_iter()
        .flat_map(|k| PINNED.map(|(error, ms)| wide_fire(k, error, ms).checksum()))
        .collect();
    assert_eq!(sums, PINS);
    // A whole cycle on is the same picture; so is any later time that falls on it.
    for k in [1, 2] {
        assert_eq!(wide_fire(k, 5_000, 0), wide_fire(k, 5_000, 4_000));
        assert_eq!(wide_fire(k, 5_000, 1_000), wide_fire(k, 5_000, 5_000));
    }
}

const PINS: [u64; 18] = [
    5_530_009_870_507_673_705,
    5_727_038_640_551_323_836,
    16_935_095_698_196_600_301,
    5_762_364_446_054_662_061,
    909_113_542_469_871_881,
    14_882_432_268_100_856_696,
    14_882_432_268_100_856_696,
    1_702_812_919_066_241_646,
    14_791_244_618_770_319_525,
    11_448_666_284_278_881_329,
    7_678_174_397_632_743_863,
    6_951_081_326_291_464_363,
    4_291_966_154_528_002_686,
    5_082_008_873_330_685_241,
    15_705_085_344_037_248_803,
    15_705_085_344_037_248_803,
    9_778_936_133_360_297_261,
    15_120_049_358_242_571_840,
];

/// What `paint_fire` must draw for `wide()` with the hull `bob` rows off its rest line, on
/// black, for an error `error_ms` old, at scene time `t`.
fn expected_fire(view: &View, bob: i32, error_ms: u64, t: Fx) -> Canvas {
    let mut canvas = canvas(view, BLACK);
    let ship = wide();
    let k = view.k;
    let ms = i64::from(t) * 1000 / 256;
    // A step is 200 ms; the nearest one, so a time rounded down to 1/256 s keeps its step.
    let step = i32::try_from((ms + 100) / 200 % 20).unwrap_or(0);
    let caught =
        i32::try_from((error_ms - FIRE_FROM_MS).min(CATCH_MS) * 160 / CATCH_MS).unwrap_or(0);
    let grown = 96 + caught;
    let sea = ship.waterline;
    let deck = sea + bob - view.len(fx(7), 3);
    let rise = (deck - (ship.top + bob)).max(4 * k);
    let strength = 86 * grown / 256;
    let radius = view.len(fx(8), 3);
    let reach = view.len(fx(7), 3);
    // The three clusters: where, how tall this tick, how tall at most, and this tick's roll.
    let clusters: Vec<(i32, i32, i32, u32, i32)> = (1..=3)
        .map(|point| {
            let x = ship.x0 + (ship.x1 - ship.x0) * point / 4;
            let roll = hash2(7, point, i32::midpoint(step, point % 2));
            let middle = i32::from(point == 2);
            let per_cent = 40 + 8 * middle + 4 * i32::try_from(roll % 5).unwrap_or(0);
            let tall = (rise * per_cent * grown / 25_600).max(2);
            let full = rise * (52 + 8 * middle) * grown / 25_600;
            (x, tall, full, roll, point)
        })
        .collect();
    for &(x, _, full, _, point) in &clusters {
        // The glow on the water: an ellipse twice as wide as it is deep, strongest at the
        // waterline, with dashes down its middle that shift every fourth step.
        let glint = hash2(7, point, -1 - step / 4);
        for dy in 1..=radius {
            for dx in -2 * radius..=2 * radius {
                let inside = radius * radius - (dx * dx / 4 + dy * dy);
                if inside >= 0 {
                    let power = u16::try_from(strength * inside / (radius * radius)).unwrap_or(0);
                    canvas.add(x + dx, sea + dy, Rgb::new(255, 120, 40), power.min(256));
                }
            }
        }
        for dy in (2..radius).filter(|dy| dy % 2 == 0) {
            let aside = i32::try_from(glint >> (dy & 15) & 3).unwrap_or(0) - 1;
            let power = u16::try_from(strength * (radius - dy) / radius).unwrap_or(0);
            for dx in -((radius - dy) / 4)..=(radius - dy) / 4 {
                canvas.add(x + aside * k + dx, sea + dy, FLAME[1], power.min(256));
            }
        }
        // Firelight: two discs on the cluster, a third and two thirds of its way up.
        for third in 1..=2 {
            let (cx, cy) = (x, deck - full * third / 3);
            for y in cy - reach..=cy + reach {
                for px in cx - reach..=cx + reach {
                    let d2 = (px - cx) * (px - cx) + (y - cy) * (y - cy);
                    if d2 > reach * reach {
                        continue;
                    }
                    let light = strength * 3 / 4;
                    let power = if 4 * d2 <= reach * reach {
                        light * 3 / 2
                    } else {
                        light / 2
                    };
                    canvas.add(
                        px,
                        y,
                        Rgb::new(255, 120, 40),
                        u16::try_from(power.clamp(0, 256)).unwrap_or(0),
                    );
                }
            }
        }
    }
    for &(x, _, full, _, point) in &clusters {
        // A puff moves on every second tick, each fire's one tick later than the one before,
        // and is a second further on in its life.
        let tick = (ms + 100 + 200 * i64::from(point)) / 400 * 400;
        let life = u64::try_from(tick + 1_000 * i64::from(point)).unwrap_or(0);
        smoke(&mut canvas, view, (x, deck - full), life);
    }
    for &(x, tall, full, roll, point) in &clusters {
        // Beside the main tongue, a tongue three fifths as high on the side towards the
        // middle of the box, and one two fifths as high on the other side; the outer pair of
        // clusters lean in, the middle one out.
        let towards = if point == 2 { -1 } else { 1 };
        let bend = k + tall / 12;
        let lean = |roll: u32| (i32::try_from(roll % 3).unwrap_or(1) - 1) * bend;
        let low = |share: i32| (tall * share / 5).max(1);
        flame(
            &mut canvas,
            (x - towards * (k + 1), deck),
            (k / 2, low(2)),
            lean(roll >> 16),
        );
        flame(
            &mut canvas,
            (x + towards * (k + 1), deck),
            (k / 2, low(3)),
            lean(roll >> 12),
        );
        flame(&mut canvas, (x, deck), (k, tall), lean(roll >> 8));
        spark(
            &mut canvas,
            k,
            (x, deck - full),
            hash2(7, point, i32::MAX),
            step,
        );
    }
    canvas
}

#[test]
fn the_fire_is_exactly_the_written_rules_at_the_pinned_times() {
    for k in [1, 2] {
        let view = View::new(k);
        for bob in [0, 1, -1] {
            for (error_ms, ms) in PINNED {
                let t = at_ms(ms);
                let mut got = canvas(&view, BLACK);
                paint_fire(&mut got, &view, &wide(), bob, 7, error_ms, t);
                let want = expected_fire(&view, bob, error_ms, t);
                let bad: Vec<_> = (0..got.pixels().len())
                    .filter(|&i| got.pixels()[i] != want.pixels()[i])
                    .take(3)
                    .map(|i| {
                        (
                            i % usize::try_from(view.w).unwrap_or(1),
                            i / usize::try_from(view.w).unwrap_or(1),
                            got.pixels()[i],
                            want.pixels()[i],
                        )
                    })
                    .collect();
                assert!(
                    bad.is_empty(),
                    "k={k} bob={bob} age={error_ms} ms={ms}: {bad:?}"
                );
            }
        }
    }
}

/// The flare of the written rules with its centre row `row` and strength `fade`.
fn expected_flare(view: &View, row: i32, fade: i32, rising: bool) -> Canvas {
    let mut canvas = canvas(view, BLACK);
    let col = 140;
    if rising {
        let len = view.len(fx(10), 3);
        for i in 1..=len.min(boxed().top - row) {
            let power = u16::try_from(70 * (len + 1 - i) / (len + 1)).unwrap_or(0);
            canvas.blend(col, row + i, Rgb::new(150, 150, 160), power);
        }
    }
    let halo = u16::try_from(fade * 140 / 256).unwrap_or(0);
    canvas.glow((col, row), Rgb::new(255, 60, 50), view.len(fx(6), 3), halo);
    let power = u16::try_from(fade).unwrap_or(0);
    let core = Rgb::new(255, 80, 60);
    canvas.rect(
        (col, row),
        (col + view.k - 1, row + view.k - 1),
        core,
        power,
    );
    canvas
}

#[test]
fn a_rising_flare_is_core_glow_and_a_fading_trail_exactly() {
    for k in [1, 2] {
        let view = View::new(k);
        for ms in [0, 200, 450, 700, 1_000, 1_199] {
            let got = flare(k, ms);
            let y = brightest_row(&got);
            assert_eq!(got, expected_flare(&view, y, 256, true), "k={k} ms={ms}");
        }
    }
}

#[test]
fn a_falling_flare_sinks_the_written_distance_and_fades_exactly() {
    for k in [1, 2] {
        let view = View::new(k);
        let rise = view.len(fx(36), 12);
        for ms in [1_200_u64, 1_500, 2_400, 3_000, 3_300] {
            let u = i32::try_from((ms - 1_200) * 256 / 2_400).unwrap_or(0);
            let y = 100 - (rise - view.len(fx(10), 4) * u / 256);
            let got = flare(k, ms);
            let want = expected_flare(&view, y, 256 - u, false);
            assert_eq!(got, want, "k={k} ms={ms}");
        }
    }
}

/// A session that is `activity` at animation clock `t_ms`, drawn by the real composer.
fn composed(c: &mut Composer, activity: Activity, t_ms: u64) -> Frame {
    let s = Session {
        id: "s".into(),
        pid: 1,
        cwd: PathBuf::from("x"),
        name: "api".into(),
        activity,
        model: Some("opus".into()),
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
    };
    let v = FleetView {
        total: 1,
        ships: vec![s],
        ..FleetView::default()
    };
    let offset = |_: u64| 0;
    let input = ComposeInput {
        view: &v,
        selected: None,
        rename: None,
        notices: &[],
        now_ms: 1_700_006_400_000,
        offset_at: &offset,
        t_ms,
        sea_ice: crate::prefs::SeaIce::Auto,
        ice_start: 0,
    };
    c.compose(&input, 136, 40)
}

/// How many cells of `frame` show flame or flare colours in their glyph's ink or backing.
fn fiery_cells(frame: &Frame) -> usize {
    let fiery = |p: Rgb| {
        p.r > 200 && p.g < 230 && p.b < 130 && u16::from(p.r) > u16::from(p.g) + u16::from(p.b) / 2
    };
    frame
        .cells()
        .iter()
        .filter(|cell| match cell {
            // A space shows no foreground: the encoder leaves it the colour of the cell it
            // worked out before.
            Cell::Glyph { ch, style, .. } => *ch != ' ' && fiery(style.fg) || fiery(style.bg),
            _ => false,
        })
        .count()
}

#[test]
fn a_session_in_error_burns_and_the_next_frame_after_it_works_again_does_not() {
    let err = || Activity::Error {
        message: "x".into(),
        since_ms: 1,
    };
    let mut sick = Composer::new();
    let mut well = Composer::new();
    let count =
        |composer: &mut Composer, activity, t_ms| fiery_cells(&composed(composer, activity, t_ms));
    // Ships sail in from the edge for up to 5 s after the first frame, so both fleets are
    // drawn past that before anything is counted.
    for t_ms in (0..=6_000).step_by(200) {
        count(&mut sick, err(), t_ms);
        count(&mut well, Activity::Working, t_ms);
    }
    let burning = count(&mut sick, err(), 6_200);
    let calm = count(&mut well, Activity::Working, 6_200);
    assert!(burning > calm + 2, "burning {burning} calm {calm}");
    let after = count(&mut sick, Activity::Working, 6_400);
    let calm = count(&mut well, Activity::Working, 6_400);
    assert_eq!(after, calm);
}
