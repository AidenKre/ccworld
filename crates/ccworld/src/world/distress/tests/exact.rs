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

/// The fire of `wide()` on black, for an error `error_ms` old, `ms` into the scene clock.
fn wide_fire(k: i32, error_ms: u64, ms: i32) -> Canvas {
    let view = View::new(k);
    let mut c = canvas(&view, BLACK);
    paint_fire(&mut c, &view, &wide(), 7, error_ms, at_ms(ms));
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
    2_759_458_313_836_109_821,
    14_329_394_727_870_664_000,
    3_314_396_381_539_958_721,
    13_036_906_480_742_929_175,
    13_528_174_194_706_210_189,
    6_163_801_340_448_986_575,
    16_593_220_093_794_066_197,
    11_107_641_670_678_677_250,
    3_786_987_022_422_789_901,
    3_922_792_566_562_919_258,
    9_963_717_859_483_590_369,
    5_554_541_179_070_340_095,
    14_686_644_010_586_211_440,
    17_967_091_364_892_729_290,
    12_841_387_608_399_262_728,
    11_850_420_261_080_011_293,
    356_631_300_016_366_171,
    10_578_588_701_814_016_877,
];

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
