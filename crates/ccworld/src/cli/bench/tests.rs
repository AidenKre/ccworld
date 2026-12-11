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
