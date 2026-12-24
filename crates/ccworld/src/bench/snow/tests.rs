//! Tests of the snow axis: its scenarios, and the snow's own cost from made-up pairs.

use super::*;
use crate::bench::figure::Unit;
use crate::bench::scenario::{self, Matrix};

#[test]
fn every_snow_is_measured_over_three_harbours_at_four_windows_and_both_rates() {
    let names: Vec<String> = Matrix::Snow
        .scenarios(Schedule::Fps5)
        .iter()
        .map(|s| s.name())
        .collect();
    assert_eq!(names.len(), 4 * 3 * 5 * 2);
    for name in [
        "136x40/basic/open/5fps",
        "136x40/basic/open/off/10fps",
        "204x60/basic/frozen/light/5fps",
        "272x80/full/frozen/10fps",
        "408x120/full/frozen/extra/10fps",
    ] {
        assert!(names.iter().any(|n| n == name), "{name}");
        assert_eq!(scenario::find(name).unwrap().name(), name);
    }
    assert!(!Matrix::Snow.with_sections());
}

/// The three figures of `scenario`.
fn figures(scenario: &str, bytes: u64, cells: u64, work: u64) -> Vec<Figure> {
    [
        ("bytes_per_second", bytes, Unit::Bytes),
        ("cells_per_second", cells, Unit::PctX100),
        ("work_us_per_second", work, Unit::Us),
    ]
    .map(|(key, value, unit)| Figure::recorded(key, scenario, value, unit))
    .to_vec()
}

#[test]
fn the_snow_alone_is_the_scenario_less_its_twin_with_the_snow_off() {
    let mut all = figures("1x1/basic/open/off/10fps", 60_000, 2_000, 3_000);
    all.extend(figures("1x1/basic/open/10fps", 160_001, 5_550, 4_500));
    all.extend(figures("1x1/basic/open/off/5fps", 90_000, 3_000, 2_000));
    all.extend(figures("1x1/basic/open/light/5fps", 80_000, 3_100, 2_000));
    // A snow with no twin measured has no line.
    all.extend(figures("1x1/full/frozen/heavy/5fps", 1, 1, 1));
    let mut out = Vec::new();
    write_alone(&all, &mut out).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "snow alone · 1x1/basic/open/10fps · bytes a second 100001 (21%) · changed cells a second 35.50% (71%) · work µs a second 1500 (10%)\n\
         snow alone · 1x1/basic/open/light/5fps · bytes a second 0 (0%) · changed cells a second 1.00% (2%) · work µs a second 0 (0%)\n"
    );
}

#[test]
fn only_a_snow_has_a_twin_and_a_name_with_none_is_normal() {
    let twin = off_twin("136x40/full/frozen/extra/5fps");
    assert_eq!(twin.as_deref(), Some("136x40/full/frozen/off/5fps"));
    assert_eq!(off_twin("136x40/full/frozen/off/5fps"), None);
    assert_eq!(
        off_twin("136x40/full/frozen/5fps").as_deref(),
        Some("136x40/full/frozen/off/5fps")
    );
    assert_eq!(off_twin("live 20 sessions"), None);
}

#[test]
fn light_and_normal_may_change_more_cells_and_the_heavier_two_any_number() {
    let judged = |snow| {
        let mut all = [
            Figure::judged(&CHANGED_CELLS, "s", 1_200),
            Figure::judged(&BYTES_PER_FRAME, "s", 5),
        ];
        judge(snow, &mut all);
        assert_eq!(all[1].budget, Some("bytes_per_frame"));
        assert_eq!(all[0].key, "changed_cells");
        all[0].budget
    };
    assert_eq!(
        Snow::ALL.map(judged),
        [
            Some("changed_cells"),
            Some("changed_cells_snow"),
            Some("changed_cells_snow"),
            None,
            None,
        ]
    );
}

#[test]
fn a_scenario_is_painted_with_the_snow_it_names() {
    let cells = |name: &str| {
        let figures = scenario::run(scenario::find(name).unwrap(), 3, &mut Vec::new()).unwrap();
        figures
            .iter()
            .find(|f| f.key == "cells_mean")
            .unwrap()
            .value
    };
    let off = cells("136x40/basic/open/off/10fps");
    let normal = cells("136x40/basic/open/10fps");
    assert!(normal > off + 100, "{off} {normal}");
}

#[test]
fn light_and_normal_snow_in_the_busy_harbour_keep_changed_cells_within_the_snow_budget() {
    // The bench's default run: 100 recorded ticks at 10 frames a second, the full fleet over
    // frozen sea, the harbour the snow is judged in.
    for name in ["136x40/full/frozen/light/10fps", "136x40/full/frozen/10fps"] {
        let figures = scenario::run(scenario::find(name).unwrap(), 100, &mut Vec::new()).unwrap();
        let cells = figures.iter().find(|f| f.key == "changed_cells").unwrap();
        assert_eq!(cells.budget, Some(CHANGED_CELLS_SNOW.key), "{name}");
        assert!(
            cells.value > 0 && CHANGED_CELLS_SNOW.holds(cells.value),
            "{name} {}",
            cells.value
        );
    }
}

#[test]
fn the_frame_between_ticks_of_a_fast_snow_writes_what_a_whole_compose_would_and_no_more_than_a_tick()
 {
    use crate::ui::compose::Composer;
    for snow in [Snow::Normal, Snow::ExtraHeavy] {
        for sea in [Sea::Open, Sea::Frozen] {
            let scenario = Scenario {
                cols: 136,
                rows: 40,
                fleet: Fleet::Basic,
                sea,
                schedule: Schedule::Fps10,
                snow,
            };
            let got = crate::bench::measure_at(6, scenario);
            // The first frame between ticks: the whole compose before it is the same as the
            // app's, so the two must agree to the byte.
            let mut whole = Composer::new().creeping();
            whole.set_snow(snow);
            whole.set_pictures(true);
            let mut prev: Option<ccworld_term::Frame> = None;
            let mut want = Vec::new();
            let mut pictures = ccworld_term::graphics::Layer::default();
            crate::bench::each_input(2, scenario, |_, input| {
                let mut out = Vec::new();
                let frame = whole.compose(input, 136, 40);
                let cells =
                    ccworld_term::diff::diff(prev.as_ref(), &frame, crate::bench::CAPS, &mut out);
                pictures.set(whole.sprites());
                pictures.append(prev.is_none(), Some(crate::bench::CELL), &mut out);
                want.push((cells as u64, out.len() as u64));
                prev = Some(frame);
            });
            assert_eq!((got[1].1, got[1].2), want[1], "{snow:?} {sea:?}");
            // Over the run and not pair by pair: a quiet tick can write less than the snow alone.
            let (mut ticks, mut between) = (0, 0);
            for pair in got.chunks(2).skip(1) {
                assert!(pair[1].1 > 0, "{snow:?} {sea:?}: {pair:?}");
                ticks += pair[0].2;
                between += pair[1].2;
            }
            assert!(between <= ticks, "{snow:?} {sea:?}: {between} {ticks}");
        }
    }
}
