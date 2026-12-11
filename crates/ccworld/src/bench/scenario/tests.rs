//! Tests for the matrix: its scenarios, what each paints and what the quick set costs. Nothing
//! larger than 272 x 80 is composed here, and no time is asserted.

use super::*;
use crate::bench::budget;
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::world::snowfall::Snow;

fn names(matrix: Matrix, schedule: Schedule) -> Vec<String> {
    matrix
        .scenarios(schedule)
        .iter()
        .map(|s| s.name())
        .collect()
}

#[test]
fn the_matrix_has_13_scenarios_at_each_of_4_windows_and_all_adds_two() {
    let standard = names(Matrix::Standard, Schedule::Fps5);
    assert_eq!(standard.len(), 52);
    let mut first = Vec::new();
    for fleet in ["empty", "one", "four", "basic"] {
        for sea in ["open", "half", "frozen"] {
            first.push(format!("136x40/{fleet}/{sea}/5fps"));
        }
    }
    first.push("136x40/full/frozen/5fps".to_string());
    assert_eq!(standard[..13], first);
    for (i, size) in ["136x40", "204x60", "272x80", "408x120"].iter().enumerate() {
        let of_size: Vec<String> = first.iter().map(|n| n.replace("136x40", size)).collect();
        assert_eq!(standard[13 * i..13 * (i + 1)], of_size);
    }
    let all = names(Matrix::All, Schedule::Fps5);
    assert_eq!(all.len(), 78);
    assert_eq!(all[..52], standard);
    assert_eq!(all[52], "680x200/empty/open/5fps");
    assert_eq!(all[77], "4000x1000/full/frozen/5fps");
    assert_eq!(
        names(Matrix::Standard, Schedule::Fps10)[0],
        "136x40/empty/open/10fps"
    );
}

#[test]
fn the_quick_set_is_seven_scenarios_and_only_it_and_one_skip_the_sections() {
    assert_eq!(
        names(Matrix::Quick, Schedule::Fps5),
        [
            "136x40/basic/open/5fps",
            "136x40/basic/frozen/5fps",
            "136x40/full/frozen/5fps",
            "272x80/basic/open/5fps",
            "272x80/full/frozen/5fps",
            "136x40/basic/open/medium/10fps",
            "136x40/basic/frozen/medium/10fps",
        ]
    );
    let one = find("204x60/four/half/10fps").unwrap();
    assert_eq!(
        names(Matrix::One(one), Schedule::Fps5),
        ["204x60/four/half/10fps"]
    );
    assert!(Matrix::Standard.with_sections() && Matrix::All.with_sections());
    assert!(!Matrix::Quick.with_sections() && !Matrix::One(one).with_sections());
}

#[test]
fn every_name_is_found_at_both_rates() {
    for schedule in [Schedule::Fps5, Schedule::Fps10] {
        for scenario in Matrix::All.scenarios(schedule) {
            assert_eq!(find(&scenario.name()), Ok(scenario));
        }
    }
}

#[test]
fn an_unknown_name_is_refused_with_the_names_listed() {
    let error = find("136x40/full/open/5fps").unwrap_err();
    assert!(
        error.starts_with("unknown scenario '136x40/full/open/5fps'"),
        "{error}"
    );
    for name in names(Matrix::All, Schedule::Fps5) {
        assert!(error.contains(&name), "{name}");
    }
}

#[test]
fn each_scenario_shows_the_ships_and_the_ice_it_names() {
    for scenario in &Matrix::Standard.scenarios(Schedule::Fps5)[..13] {
        let view = scenario.view(true);
        let name = scenario.name();
        let word = |at: usize| name.split('/').nth(at).unwrap();
        let ships = match word(1) {
            "empty" => 0,
            "one" => 1,
            "four" => 4,
            _ => 12,
        };
        assert_eq!((view.ships.len(), view.total), (ships, ships), "{name}");
        let offset: &dyn Fn(u64) -> i32 = &|_| 0;
        let mut composer = Composer::new();
        composer.compose(
            &ComposeInput {
                view: &view,
                selected: None,
                rename: None,
                notices: &[],
                now_ms: NOW_MS,
                offset_at: offset,
                t_ms: 0,
                sea_ice: SeaIce::Auto,
                ice_start: 0,
            },
            scenario.cols,
            scenario.rows,
        );
        let ice = match word(2) {
            "open" => 0,
            "half" => 500,
            _ => 1000,
        };
        assert_eq!(composer.ice_shown(), ice, "{name}");
    }
}

#[test]
fn the_full_fleet_has_its_last_ship_arrive() {
    let full = Scenario::of(Profile::Full, 136, 40, Schedule::Fps5);
    assert_eq!(full.view(false), full_fleet(NOW_MS, false));
    assert_eq!(full.view(true), full_fleet(NOW_MS, true));
}

#[test]
fn a_scenario_writes_the_same_cells_and_bytes_on_every_run() {
    let scenario = find("136x40/four/half/5fps").unwrap();
    let painted = || -> Vec<(u64, u64)> {
        let samples = measure_at(40, scenario);
        samples.iter().map(|s| (s.1, s.2)).collect()
    };
    let first = painted();
    assert_eq!(first, painted());
    assert!(first[0].0 > 0 && first[0].1 > 0);
}

#[test]
fn every_quick_scenario_keeps_the_byte_and_cell_budgets_per_period() {
    let mut judged = 0;
    for scenario in Matrix::Quick.scenarios(Schedule::Fps5) {
        let name = scenario.name();
        let mut out = Vec::new();
        let figures = run(scenario, 40, &mut out).unwrap();
        assert!(figures.iter().all(|f| f.scenario == name));
        let of = |key: &str| figures.iter().find(|f| f.key == key).unwrap().value;
        let a_tick = u64::from(scenario.schedule.frames_per_period());
        assert_eq!(of("frames"), 40 * a_tick);
        let cells = if scenario.snow == Snow::Medium {
            budget::CHANGED_CELLS_SNOW
        } else {
            budget::CHANGED_CELLS
        };
        let judged_as = |key: &str| figures.iter().find(|f| f.key == key).unwrap().budget;
        assert_eq!(judged_as("changed_cells"), Some(cells.key), "{name}");
        for (key, budget) in [
            ("bytes_per_frame", budget::BYTES_PER_FRAME),
            ("changed_cells", cells),
        ] {
            let value = of(key);
            assert!(value > 0 && budget.holds(value), "{name} {value}");
            judged += 1;
        }
        let line = String::from_utf8(out).unwrap();
        let share = of("changed_cells");
        let starts = format!("scenario {name} · bytes {}/", of("bytes_per_frame"));
        assert!(line.starts_with(&starts), "{line}");
        let rest = format!(
            "/{}/{} · changed cells {}.{:02}% · work µs ",
            of("bytes_p95"),
            of("bytes_max"),
            share / 100,
            share % 100,
        );
        assert!(line.contains(&rest), "{line}");
        let ends = format!(
            " · frame µs p99 {} · bytes a second {}\n",
            of("frame_p99"),
            of("bytes_per_second"),
        );
        assert!(line.ends_with(&ends), "{line}");
    }
    assert_eq!(judged, 14);
}
