//! Tests for the profiler's estimate of its own memory, which a report sets against the
//! process's peak resident memory: it has to include what thinning a full run file held.

use super::*;

/// A run of `seconds` samples into a file of at most `max_bytes`; the last summary's estimate
/// and the file's own high-water mark of thinning.
fn run(max_bytes: u64, seconds: u64) -> (u64, usize) {
    let mut rig = rig(Options {
        max_bytes,
        ..Options::default()
    });
    for second in 1..=seconds {
        rig.step_at(second);
    }
    rig.sampler.finish();
    let summary = rig.of_kind("summary").pop().unwrap();
    let est = num(&summary, "self_rss_est").unwrap();
    (est, rig.sampler.file.thin_peak_bytes())
}

#[test]
fn the_estimate_counts_what_thinning_a_full_file_held() {
    let (roomy, never) = run(4 << 20, 40);
    assert_eq!(never, 0);
    // A file that holds about twenty lines is thinned over and over in forty seconds.
    let (cramped, peak) = run(6_000, 40);
    assert!(peak > 64 * 1024, "the thin peak is {peak}");
    // The two final summaries may differ by a digit, which the line buffers count twice.
    assert!(
        (cramped - roomy).abs_diff(peak as u64) <= 8,
        "{cramped} {roomy} {peak}"
    );
}

#[test]
fn a_sample_line_carries_the_estimate_it_has_so_far() {
    let mut rig = rig(Options {
        max_bytes: 6_000,
        ..Options::default()
    });
    for second in 1..=40 {
        rig.step_at(second);
    }
    let samples = rig.of_kind("sample");
    let est = all(&samples, "self_rss_est");
    // Thinning has not happened in the first lines and has by the last.
    assert!(est.last() > est.first(), "{est:?}");
    assert!(est.windows(2).all(|w| w[0] <= w[1]), "{est:?}");
}
