//! Exact-pixel tests of the fire and flare against the written rules, and the real state path.

use super::*;

/// A box wide enough that the three flames' glows and puffs never touch.
fn wide() -> DrawnShip {
    DrawnShip {
        x0: 20,
        top: 100,
        x1: 340,
        waterline: 150,
        spot: (180, 145),
    }
}

const SMOKE_RGB: Rgb = Rgb::new(90, 94, 104);

/// What `paint_fire` must draw for `wide()` on black, worked out here from the written rules:
/// glow and flames per point, one puff per flame. `t` is the scene time in 1/256 s.
fn expected_fire(view: &View, key: u64, t: Fx) -> Canvas {
    let mut canvas = canvas(view, BLACK);
    let ship = wide();
    let ms = t * 1000 / 256;
    let step = ms / 400 % 10;
    let base = ship.waterline - view.len(fx(5), 2);
    let radius = view.len(fx(8), 3);
    for point in 1..=3_i32 {
        let col = ship.x0 + (ship.x1 - ship.x0) * point / 4;
        for dy in 1..=radius {
            for dx in -2 * radius..=2 * radius {
                let d2 = dx * dx / 4 + dy * dy;
                if d2 <= radius * radius {
                    let power = 90 * (radius * radius - d2) / (radius * radius);
                    let power = u16::try_from(power).unwrap_or(0);
                    canvas.add(col + dx, ship.waterline + dy, Rgb::new(255, 120, 40), power);
                }
            }
        }
        let tall = 2 + i32::try_from(hash2(key, point, step) % 4).unwrap_or(0);
        for row in 0..tall {
            let tier = usize::try_from(row * 3 / tall).unwrap_or(0);
            canvas.hline(col, col + view.k - 1, base - row, FLAME[tier], 256);
        }
        let life = ms + point * 1_000;
        let age = life % 4_000 * 256 / 4_000;
        let top = base - tall - view.len(fx(14), 4) * age / 256;
        let power = u16::try_from(120 * (256 - age) / 256).unwrap_or(0);
        let corner = (col + view.k - 1, top + view.k - 1);
        canvas.rect((col, top), corner, SMOKE_RGB, power);
    }
    canvas
}

#[test]
fn the_fire_is_exactly_the_written_flames_smoke_and_glow_at_many_times() {
    for k in [1, 2] {
        let view = View::new(k);
        for ms in [0, 130, 400, 1_000, 1_650, 2_900, 3_999, 4_000, 7_300, 9_990] {
            let t = at_ms(ms);
            let mut got = canvas(&view, BLACK);
            paint_fire(&mut got, &view, &wide(), 7, 5_000, t);
            let want = expected_fire(&view, 7, t);
            let bad: Vec<_> = (0..got.pixels().len())
                .map(|i| (i, got.pixels()[i], want.pixels()[i]))
                .filter(|(_, g, w)| g != w)
                .take(3)
                .collect();
            assert!(bad.is_empty(), "k={k} ms={ms}: {bad:?}");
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
        tokens_per_sec: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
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
    };
    c.compose(&input, 136, 40, Caps { text_scale: false })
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
            Cell::Glyph { style, .. } => fiery(style.fg) || fiery(style.bg),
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
