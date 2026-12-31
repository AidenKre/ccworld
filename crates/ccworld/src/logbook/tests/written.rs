//! The logbook read back in the order it was written, over lines written by hand.

use std::fs;

use super::*;

/// A state can have begun before the line written ahead of it, so the order of the states is
/// the order of the lines; and a plan limit keeps its reset.
#[test]
fn the_logbook_gives_its_entries_as_written_with_each_plan_limits_reset() {
    let (_tmp, paths) = world("written");
    let lines = format!(
        "{{\"t\":900,\"k\":\"working\",\"id\":\"{A}\"}}\n\
         {{\"t\":500,\"k\":\"blocked\",\"id\":\"{A}\"}}\n\
         {{\"t\":950,\"k\":\"plan-limit\",\"until\":77}}\n\
         {{\"t\":2000,\"k\":\"plan-limit\",\"until\":88}}\n"
    );
    fs::write(paths.logbook_file(), lines).unwrap();
    let log = Logbook::open(&paths, 1_000);
    let reading = log.written(0, 1_500).unwrap();
    let got: Vec<_> = reading.entries.iter().map(|e| (e.kind, e.at_ms)).collect();
    assert_eq!(
        got,
        [
            (Kind::Working, 900),
            (Kind::Blocked, 500),
            (Kind::PlanLimit, 950),
            (Kind::Opened, 1_000),
        ]
    );
    assert_eq!(reading.resets, [(950, 77)]);
}

#[test]
fn a_plan_limit_is_logged_at_the_time_the_first_session_under_it_hit_it() {
    let (_tmp, paths) = world("limit-since");
    let limited = |resets_at_s, since_ms| Activity::Limited {
        resets_at_s,
        since_ms,
    };
    let mut seen = view(&[
        (A, limited(50, T0 - 3_000)),
        (B, limited(50, T0 - 5_000)),
        // Under another limit, whose time says nothing of this one.
        (C, limited(40, T0 - 9_000)),
    ]);
    seen.plan_limit = Some(PlanLimit {
        window: "seven_day".to_owned(),
        resets_at_s: 50,
        hit_ms: T0,
    });
    let mut log = Logbook::open(&paths, T0);
    log.note(&seen, false, T0 + 1_000);
    let reading = log.written(T0 - 10_000, T0 + 1_000).unwrap();
    assert_eq!(reading.resets, [(T0 - 5_000, 50)]);
}

#[test]
fn a_session_cut_off_is_logged_and_read_back_as_that() {
    let (_tmp, paths) = world("cut-off");
    let cut_off = Activity::CutOff {
        since_ms: T0 + 2_000,
    };
    let mut log = Logbook::open(&paths, T0);
    log.note(&view(&[(A, idle(T0 + 2_100))]), false, T0 + 2_100);
    log.note(&view(&[(A, cut_off)]), false, T0 + 122_000);
    let reading = log.written(0, T0 + 122_000).unwrap();
    let about = reading.entries.iter().filter(|e| e.id.is_some());
    let got: Vec<_> = about.map(|e| (e.kind, e.at_ms - T0)).collect();
    assert_eq!(got, [(Kind::Arrived, 2_100), (Kind::CutOff, 2_000)]);
}
