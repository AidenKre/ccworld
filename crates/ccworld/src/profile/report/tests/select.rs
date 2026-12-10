//! Tests for choosing runs: all, the newest few, those started within an age.

use super::*;

fn profile_dir(dir: &TempDir) -> std::path::PathBuf {
    dir.path().join("profile")
}

/// Runs started at 1000, 2000 and 3000, of 1, 2 and 3 seconds; the `n`th has `n` seconds.
fn three() -> TempDir {
    let dir = TempDir::new("report-select");
    for (n, start) in [(1, 1000), (2, 2000), (3, 3000)] {
        write_run(&dir, start, &seconds(start, n, |_, _| {}));
    }
    dir
}

fn time(dir: &TempDir, select: Select, now_s: u64) -> Option<u64> {
    build(&profile_dir(dir), select, now_s).map(|r| r.all.time_ms)
}

#[test]
fn all_takes_every_run() {
    assert_eq!(time(&three(), Select::All, 0), Some(6000));
}

#[test]
fn last_takes_the_newest_runs() {
    let dir = three();
    assert_eq!(time(&dir, Select::Last(1), 0), Some(3000));
    assert_eq!(time(&dir, Select::Last(2), 0), Some(5000));
    assert_eq!(time(&dir, Select::Last(3), 0), Some(6000));
    assert_eq!(time(&dir, Select::Last(99), 0), Some(6000));
}

#[test]
fn since_takes_runs_started_within_the_age_and_a_run_exactly_at_its_edge() {
    let dir = three();
    // Now is 3500: an age of 500 s reaches back to 3000.
    assert_eq!(time(&dir, Select::Since(500), 3500), Some(3000));
    assert_eq!(time(&dir, Select::Since(499), 3500), None);
    assert_eq!(time(&dir, Select::Since(1500), 3500), Some(5000));
    assert_eq!(time(&dir, Select::Since(2499), 3500), Some(5000));
    assert_eq!(time(&dir, Select::Since(2500), 3500), Some(6000));
    assert_eq!(time(&dir, Select::Since(1_000_000), 3500), Some(6000));
}

#[test]
fn an_age_that_reaches_no_run_has_no_report() {
    assert_eq!(time(&three(), Select::Since(10), 9000), None);
}

#[test]
fn other_files_are_not_runs() {
    let dir = three();
    dir.write("profile/notes.txt", "x");
    dir.write("profile/run-1.jsonl.tmp", "x");
    assert_eq!(time(&dir, Select::All, 0), Some(6000));
    assert_eq!(
        start_of(std::path::Path::new("/p/run-0000000042.jsonl")),
        Some(42)
    );
    assert_eq!(start_of(std::path::Path::new("/p/other")), None);
}
