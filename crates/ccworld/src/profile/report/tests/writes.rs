//! The writes to the terminal in a report: read from each run's last summary, and said to be
//! missing for runs that did not time them.

use super::*;

/// A run of one drawn frame whose summary has `more` members.
fn run(start_s: u64, more: &str) -> Vec<String> {
    vec![
        header(start_s, 1000),
        S::at(1000).line(),
        format!(r#"{{"kind":"summary","frames":1,"frame_p99_us":40{more}}}"#),
    ]
}

const TIMED: &str = r#","writes":5,"write_mean_us":300,"write_p99_us":800,"write_max_us":9000"#;

#[test]
fn the_writes_are_a_figure_of_their_own_outside_the_frame_time() {
    let dir = TempDir::new("writes");
    write_run(&dir, 100, &run(100, TIMED));
    let report = build(&dir.path().join("profile"), Select::All, 200).unwrap();
    let writes = report.writes;
    assert_eq!(
        (writes.count, writes.mean_us(), writes.p99_us, writes.max_us),
        (5, Some(300), 800, 9000)
    );
    assert_eq!(writes.runs_without, 0);
    // No frame figure has them in it, and they have no verdict.
    assert_eq!(report.frame_p99_us, Some(40));
    let said = text(&report);
    assert!(
        said.contains("5 writes: mean 300 us, p99 800 us (worst run), max 9000 us"),
        "{said}"
    );
    assert!(json(&report).contains(r#""writes":{"count":5,"mean_us":300,"#));
}

#[test]
fn an_old_run_file_is_still_read_and_its_report_says_the_figure_is_missing() {
    let dir = TempDir::new("writes");
    write_run(&dir, 100, &run(100, ""));
    let report = build(&dir.path().join("profile"), Select::All, 200).unwrap();
    assert_eq!((report.runs, report.frame_p99_us), (1, Some(40)));
    assert!(text(&report).contains("the figure is missing"));
    assert!(json(&report).contains(r#""mean_us":null"#));

    write_run(&dir, 150, &run(150, TIMED));
    let both = build(&dir.path().join("profile"), Select::All, 200).unwrap();
    assert_eq!((both.writes.count, both.writes.runs_without), (5, 1));
    assert!(text(&both).contains("missing from 1 of 2 runs"));
}
