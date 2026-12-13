//! Tests that a report says which window sizes its samples were taken at, for how much of
//! the time, and how often the size changed within a run.

use super::*;
use crate::profile::report::sizes::Sizes;

const A: (u64, u64) = (272, 80);
const B: (u64, u64) = (136, 40);

/// A run of one-second samples of these sizes, in order.
fn sized(start_s: u64, sizes: &[Option<(u64, u64)>]) -> Vec<String> {
    seconds(start_s, sizes.len() as u64, |s, i| {
        s.size = sizes[usize::try_from(i - 1).unwrap()];
    })
}

/// The report of one run per list of sizes.
fn report_of(runs: &[&[Option<(u64, u64)>]]) -> Report {
    let dir = TempDir::new("report-sizes");
    for (start, sizes) in (100..).step_by(100).zip(runs) {
        write_run(&dir, start, &sized(start, sizes));
    }
    build(&dir.path().join("profile"), Select::All, 0).unwrap()
}

/// The text's line about window sizes.
fn line(report: &Report) -> String {
    let text = render::text(report);
    text.lines()
        .find(|l| l.starts_with("Window sizes"))
        .unwrap_or_else(|| panic!("{text}"))
        .to_string()
}

#[test]
fn the_text_lists_sizes_longest_held_first_with_their_shares_and_the_changes() {
    let report = report_of(&[&[Some(B), Some(A), Some(A), Some(A)]]);
    assert_eq!(
        line(&report),
        "Window sizes (columns x rows): 272x80 75.00%, 136x40 25.00%; changed 1 time"
    );
    let text = render::text(&report);
    assert!(
        text.contains("changed 1 time\n\nRuns and their builds\n"),
        "{text}"
    );
}

#[test]
fn a_size_counts_for_the_time_its_sample_stands_for() {
    let dir = TempDir::new("report-sizes-thinned");
    let at = |t_ms, size| {
        let size = Some(size);
        S {
            size,
            ..S::at(t_ms)
        }
        .line()
    };
    // The last one's time does not advance, so it stands for nothing (decision 0093).
    let lines = [header(100, 1000), at(9000, A), at(10_000, B), at(10_000, A)];
    write_run(&dir, 100, &lines);
    let report = build(&dir.path().join("profile"), Select::All, 0).unwrap();
    assert_eq!(
        line(&report),
        "Window sizes (columns x rows): 272x80 90.00%, 136x40 10.00%; changed 1 time"
    );
}

#[test]
fn going_back_to_a_size_is_another_change() {
    let back = report_of(&[&[Some(A), Some(B), Some(A)]]);
    assert_eq!(back.sizes.changes, 2);
    assert!(line(&back).ends_with("; changed 2 times"));
    let same = report_of(&[&[Some(A), Some(A)]]);
    assert_eq!(
        line(&same),
        "Window sizes (columns x rows): 272x80 100.00%; changed 0 times"
    );
}

#[test]
fn a_different_size_in_the_next_run_is_not_a_change() {
    let report = report_of(&[&[Some(A), Some(A)], &[Some(B)]]);
    assert_eq!(
        line(&report),
        "Window sizes (columns x rows): 272x80 66.67%, 136x40 33.33%; changed 0 times"
    );
}

#[test]
fn samples_without_a_size_are_left_out_of_shares_and_changes() {
    // Zero is what a sample taken before the first frame says.
    let report = report_of(&[&[
        Some((0, 0)),
        Some(A),
        None,
        Some((0, 80)),
        Some((272, 0)),
        Some(B),
    ]]);
    assert_eq!(
        line(&report),
        "Window sizes (columns x rows): 136x40 50.00%, 272x80 50.00%; changed 1 time"
    );
    assert_eq!(report.all.time_ms, 6000);
}

#[test]
fn a_run_that_never_says_its_size_still_reports_and_says_unknown() {
    let report = report_of(&[&[None, None]]);
    assert_eq!(report.sizes, Sizes::default());
    assert_eq!(report.all.time_ms, 2000);
    assert_eq!(line(&report), "Window sizes (columns x rows): unknown");
}

#[test]
fn only_the_four_longest_held_are_named_and_the_rest_are_counted() {
    let sizes = [(10, 5), (20, 5), (30, 5), (40, 5)].map(Some);
    let four = report_of(&[&sizes]);
    assert_eq!(
        line(&four),
        "Window sizes (columns x rows): 10x5 25.00%, 20x5 25.00%, 30x5 25.00%, 40x5 25.00%; changed 3 times"
    );
    let many = report_of(&[&[
        Some((60, 5)),
        Some((50, 5)),
        Some((40, 5)),
        Some((30, 6)),
        Some((30, 5)),
        Some((30, 5)),
        Some((20, 5)),
        Some((10, 5)),
    ]]);
    assert_eq!(
        line(&many),
        "Window sizes (columns x rows): 30x5 25.00%, 10x5 12.50%, 20x5 12.50%, 30x6 12.50%, 3 others 37.50%; changed 6 times"
    );
    let five = report_of(&[&[1, 2, 3, 4, 5].map(|cols| Some((cols, 5)))]);
    assert!(
        line(&five).ends_with("4x5 20.00%, 1 other 20.00%; changed 4 times"),
        "{}",
        line(&five)
    );
}

#[test]
fn the_json_carries_the_sizes_the_others_and_the_changes() {
    let report = report_of(&[&[1, 1, 1, 2, 3, 4, 5, 6].map(|cols| Some((cols, 9)))]);
    let json = render::json(&report);
    assert!(
        json.contains(
            r#""window_sizes":[{"cols":1,"rows":9,"share_pct_x100":3750},{"cols":2,"rows":9,"share_pct_x100":1250},{"cols":3,"rows":9,"share_pct_x100":1250},{"cols":4,"rows":9,"share_pct_x100":1250}],"window_others":2,"window_others_pct_x100":2500,"window_changes":5,"#
        ),
        "{json}"
    );
    let unknown = render::json(&report_of(&[&[None]]));
    assert!(
        unknown.contains(
            r#""window_sizes":[],"window_others":0,"window_others_pct_x100":0,"window_changes":0,"#
        ),
        "{unknown}"
    );
}
