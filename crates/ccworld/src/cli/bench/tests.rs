//! Tests for the flags of `bench` that have no test in `cli`.

use super::*;

/// The schedule `bench` with `rest` asks for, or why it cannot.
fn schedule_of(rest: &[&str]) -> Result<Schedule, String> {
    let rest: Vec<String> = rest.iter().map(ToString::to_string).collect();
    parse_bench(&rest).map(|command| match command {
        Command::Bench { schedule, .. } => schedule,
        other => panic!("not a bench: {other:?}"),
    })
}

#[test]
fn fps_takes_5_and_10_and_defaults_to_5() {
    assert_eq!(schedule_of(&[]), Ok(Schedule::Fps5));
    assert_eq!(schedule_of(&["--fps", "5"]), Ok(Schedule::Fps5));
    assert_eq!(
        schedule_of(&["--fps", "10", "--check"]),
        Ok(Schedule::Fps10)
    );
}

#[test]
fn any_other_fps_is_refused() {
    for rest in [
        &["--fps"][..],
        &["--fps", "0"],
        &["--fps", "7"],
        &["--fps", "20"],
        &["--fps", "x"],
        &["--fps", "-5"],
    ] {
        assert_eq!(
            schedule_of(rest),
            Err("--fps needs 5 or 10".to_string()),
            "{rest:?}"
        );
    }
}

/// The scenarios, `--json` and rate `bench` with `rest` asks for, or why it cannot.
fn matrix_of(rest: &[&str]) -> Result<(Matrix, bool, Schedule), String> {
    let rest: Vec<String> = rest.iter().map(ToString::to_string).collect();
    parse_bench(&rest).map(|command| match command {
        Command::Bench {
            matrix,
            json,
            schedule,
            ..
        } => (matrix, json, schedule),
        other => panic!("not a bench: {other:?}"),
    })
}

#[test]
fn the_scenarios_and_json_are_read() {
    let five = Schedule::Fps5;
    assert_eq!(matrix_of(&[]), Ok((Matrix::Standard, false, five)));
    assert_eq!(matrix_of(&["--all"]), Ok((Matrix::All, false, five)));
    assert_eq!(
        matrix_of(&["--quick", "--json"]),
        Ok((Matrix::Quick, true, five))
    );
    assert_eq!(matrix_of(&["--snow"]), Ok((Matrix::Snow, false, five)));
    let name = "272x80/one/frozen/10fps";
    let one = Matrix::One(scenario::find(name).unwrap());
    assert_eq!(
        matrix_of(&["--scenario", name]),
        Ok((one, false, Schedule::Fps5))
    );
    assert_eq!(
        matrix_of(&["--fps", "10", "--scenario", name]),
        Ok((one, false, Schedule::Fps10))
    );
}

#[test]
fn a_bad_choice_of_scenarios_is_refused() {
    let two = "choose one of --all, --quick, --snow and --scenario";
    for rest in [
        &["--all", "--quick"][..],
        &["--quick", "--scenario", "136x40/one/open/5fps"],
        &["--scenario", "136x40/one/open/5fps", "--all"],
    ] {
        assert_eq!(matrix_of(rest), Err(two.to_string()), "{rest:?}");
    }
    assert_eq!(
        matrix_of(&["--scenario"]),
        Err("--scenario needs a name".to_string())
    );
    assert_eq!(
        matrix_of(&["--scenario", "nope"]),
        Err(scenario::find("nope").unwrap_err())
    );
    assert_eq!(
        matrix_of(&["--scenario", "136x40/one/open/5fps", "--fps", "10"]),
        Err("--fps does not match the rate in the scenario's name".to_string())
    );
}
