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
