//! Tests for the run files: names, keeping the newest fifty, privacy, the size cap and what
//! thinning keeps.

use super::plan::{RECENT_LINES, SAMPLE, thinned};
use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::{PermissionsExt, symlink};

const HEADER: &str = r#"{"kind":"run","format":1}"#;

fn sample(n: u64) -> String {
    format!(r#"{{"kind":"sample","t_ms":{n}}}"#)
}

fn summary(n: u64) -> String {
    format!(r#"{{"kind":"summary","t_ms":{n}}}"#)
}

fn names(dir: &Path) -> Vec<String> {
    list(dir)
        .iter()
        .filter_map(|p| p.file_name()?.to_str().map(str::to_string))
        .collect()
}

fn text(run: &RunFile) -> String {
    fs::read_to_string(run.path()).unwrap()
}

#[test]
fn names_are_fixed_width_so_they_sort_by_start_and_only_ours_are_listed() {
    assert_eq!(file_name(1_700_000_000), "run-1700000000.jsonl");
    assert_eq!(file_name(5), "run-0000000005.jsonl");
    let dir = TempDir::new("profile-list");
    for name in [
        "run-1700000000.jsonl",
        "run-1600000000.jsonl",
        "run-.jsonl",
        "run-17x.jsonl",
        "run-1700000000.json",
        "notes.txt",
        "ccworld-1700000000-000000.jsonl",
    ] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    assert_eq!(
        names(dir.path()),
        ["run-1600000000.jsonl", "run-1700000000.jsonl"]
    );
    assert_eq!(names(&dir.path().join("missing")), Vec::<String>::new());
}

#[test]
fn only_regular_files_are_counted_or_removed() {
    let dir = TempDir::new("profile-regular");
    fs::create_dir(dir.path().join(file_name(10))).unwrap();
    fs::write(dir.path().join("elsewhere.txt"), "mine").unwrap();
    symlink(
        dir.path().join("elsewhere.txt"),
        dir.path().join(file_name(20)),
    )
    .unwrap();
    for start in [100, 200, 300] {
        fs::write(dir.path().join(file_name(start)), "").unwrap();
    }
    RunFile::create(dir.path(), 400, HEADER, 1000, 3).unwrap();
    assert_eq!(
        names(dir.path()),
        [file_name(200), file_name(300), file_name(400)]
    );
    assert!(dir.path().join(file_name(10)).is_dir());
    assert!(dir.path().join(file_name(20)).is_symlink());
    assert_eq!(
        fs::read_to_string(dir.path().join("elsewhere.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn the_newest_fifty_runs_are_kept_and_fifty_one_prune_the_oldest() {
    let dir = TempDir::new("profile-fifty");
    for start in 0..49 {
        fs::write(dir.path().join(file_name(1_000 + start)), "").unwrap();
    }
    RunFile::create(dir.path(), 5_000, HEADER, 1000, KEEP_RUNS).unwrap();
    assert_eq!(list(dir.path()).len(), 50);
    assert_eq!(names(dir.path()).first(), Some(&file_name(1_000)));
    RunFile::create(dir.path(), 6_000, HEADER, 1000, KEEP_RUNS).unwrap();
    let left = names(dir.path());
    assert_eq!(left.len(), 50);
    assert_eq!(left.first(), Some(&file_name(1_001)));
    assert_eq!(left.last(), Some(&file_name(6_000)));
    assert_eq!(KEEP_RUNS, 50);
}

#[test]
fn a_run_older_than_every_file_there_is_not_pruned_away() {
    let dir = TempDir::new("profile-skew");
    for start in [900, 901, 902] {
        fs::write(dir.path().join(file_name(start)), "").unwrap();
    }
    let run = RunFile::create(dir.path(), 5, HEADER, 1000, 2).unwrap();
    assert!(run.path().exists());
    assert_eq!(names(dir.path()), [file_name(5), file_name(902)]);
}

#[test]
fn a_second_run_in_the_same_second_gets_its_own_file() {
    let dir = TempDir::new("profile-twice");
    let first = RunFile::create(dir.path(), 700, "{\"kind\":\"run\",\"n\":1}", 1000, 9).unwrap();
    let second = RunFile::create(dir.path(), 700, "{\"kind\":\"run\",\"n\":2}", 1000, 9).unwrap();
    assert_eq!(first.path(), dir.path().join(file_name(700)));
    assert_eq!(second.path(), dir.path().join(file_name(701)));
    assert!(text(&first).contains("\"n\":1"));
    assert!(text(&second).contains("\"n\":2"));
}

#[test]
fn creating_fails_when_the_directory_is_missing() {
    let dir = TempDir::new("profile-nodir");
    let got = RunFile::create(&dir.path().join("none"), 1, HEADER, 1000, 3);
    assert!(got.is_err());
}

#[test]
fn the_file_is_private_and_starts_with_the_header() {
    let dir = TempDir::new("profile-mode");
    let run = RunFile::create(dir.path(), 100, HEADER, 1000, 5).unwrap();
    let mode = fs::metadata(run.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(text(&run), format!("{HEADER}\n"));
    assert_eq!(run.size(), HEADER.len() as u64 + 1);
}

#[test]
fn lines_are_appended_whole_and_counted() {
    let dir = TempDir::new("profile-append");
    let mut run = RunFile::create(dir.path(), 100, HEADER, 100_000, 5).unwrap();
    run.append(&sample(1)).unwrap();
    run.append(&summary(2)).unwrap();
    let want = format!("{HEADER}\n{}\n{}\n", sample(1), summary(2));
    assert_eq!(text(&run), want);
    assert_eq!(run.size(), want.len() as u64);
}

#[test]
fn the_file_never_passes_its_cap_and_keeps_the_header_the_last_summary_and_the_newest() {
    let dir = TempDir::new("profile-cap");
    let cap = 4_000;
    let mut run = RunFile::create(dir.path(), 100, HEADER, cap, 5).unwrap();
    for n in 1..=400 {
        run.append(&sample(n)).unwrap();
        if n % 60 == 0 {
            run.append(&summary(n)).unwrap();
        }
        let on_disk = fs::metadata(run.path()).unwrap().len();
        assert!(on_disk <= cap, "{on_disk} bytes after sample {n}");
        assert_eq!(on_disk, run.size());
    }
    let body = text(&run);
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(lines.first(), Some(&HEADER));
    assert!(lines.contains(&summary(360).as_str()), "{body}");
    assert_eq!(lines.last(), Some(&sample(400).as_str()));
    assert!(lines.len() < 400, "{} lines", lines.len());
    // Older samples are thinner than newer ones: the oldest gap is wide, the newest is one.
    let kept: Vec<u64> = lines
        .iter()
        .filter(|l| l.starts_with(SAMPLE))
        .filter_map(|l| l.trim_end_matches('}').rsplit(':').next()?.parse().ok())
        .collect();
    let gaps: Vec<u64> = kept.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(gaps.last(), Some(&1), "{kept:?}");
    assert!(gaps.first() > Some(&1), "{kept:?}");
}

#[test]
fn a_line_that_exactly_fills_the_cap_stays_and_one_more_byte_thins() {
    let dir = TempDir::new("profile-edge");
    let (one, two, three) = (sample(11), sample(22), sample(33));
    let cap = (HEADER.len() + 1 + 2 * (one.len() + 1)) as u64;
    let mut run = RunFile::create(dir.path(), 100, HEADER, cap, 5).unwrap();
    run.append(&one).unwrap();
    run.append(&two).unwrap();
    assert_eq!(run.size(), cap);
    assert_eq!(text(&run), format!("{HEADER}\n{one}\n{two}\n"));
    run.append(&three).unwrap();
    assert_eq!(run.size(), cap);
    assert_eq!(text(&run), format!("{HEADER}\n{two}\n{three}\n"));
}

#[test]
fn summaries_alone_are_held_to_the_cap_too() {
    let dir = TempDir::new("profile-summaries");
    let cap = 2_000;
    let mut run = RunFile::create(dir.path(), 100, HEADER, cap, 5).unwrap();
    for n in 1..=200 {
        run.append(&summary(n * 60_000)).unwrap();
        assert!(run.size() <= cap, "{} after summary {n}", run.size());
    }
    let body = text(&run);
    assert!(body.starts_with(HEADER));
    assert!(body.trim_end().ends_with(&summary(200 * 60_000)), "{body}");
}

#[test]
fn a_file_that_vanished_is_started_over_from_its_header() {
    let dir = TempDir::new("profile-vanished");
    let mut run = RunFile::create(dir.path(), 100, HEADER, 300, 5).unwrap();
    run.append(&sample(1)).unwrap();
    fs::remove_file(run.path()).unwrap();
    for n in 2..=20 {
        run.append(&sample(n)).unwrap();
    }
    let body = text(&run);
    assert!(body.starts_with(HEADER), "{body}");
    assert!(body.trim_end().ends_with(&sample(20)));
    assert!(run.size() <= 300);
}

#[test]
fn thinning_drops_every_second_old_sample_before_any_summary() {
    let mut lines = vec![HEADER.to_string()];
    for n in 0..10 {
        lines.push(sample(n));
    }
    lines.push(summary(100));
    for n in 10..13 {
        lines.push(sample(n));
    }
    lines.push(summary(200));
    let text = lines.join("\n") + "\n";
    let target = text.len() - (sample(0).len() + 1) * 4;
    let got = thinned(&text, target);
    let kept: Vec<&str> = got.lines().collect();
    assert_eq!(kept.len(), lines.len() - 5);
    assert!(kept.contains(&summary(100).as_str()));
    assert!(kept.contains(&summary(200).as_str()));
    assert_eq!(kept.first(), Some(&HEADER));
    assert!(got.len() <= target);
    // Every second sample of the old ones goes, the oldest first: the first, third, and so on.
    assert!(!kept.contains(&sample(0).as_str()));
    assert!(kept.contains(&sample(1).as_str()));
    assert!(!kept.contains(&sample(2).as_str()));
}

#[test]
fn thinning_leaves_text_already_small_enough_alone() {
    let text = format!("{HEADER}\n{}\n{}\n", sample(1), summary(2));
    assert_eq!(thinned(&text, text.len()), text);
    assert_eq!(thinned("", 0), "");
}

#[test]
fn the_newest_lines_are_the_last_to_go() {
    let total = 1_500u64;
    let mut text = format!("{HEADER}\n");
    for n in 0..total {
        text.push_str(&sample(n));
        text.push('\n');
    }
    let got = thinned(&text, text.len() / 2);
    let kept: Vec<&str> = got.lines().collect();
    assert!(got.len() <= text.len() / 2);
    for n in total - RECENT_LINES as u64..total {
        assert!(
            kept.contains(&sample(n).as_str()),
            "recent sample {n} was thinned"
        );
    }
    assert!(kept.len() < 900);
}

#[test]
fn when_thinning_cannot_reach_the_target_the_oldest_lines_go_but_not_the_header_or_summary() {
    let mut text = format!("{HEADER}\n{}\n", summary(5));
    for n in 0..20 {
        text.push_str(&sample(n));
        text.push('\n');
    }
    let target = HEADER.len() + summary(5).len() + 2 + sample(19).len() + 1;
    let got = thinned(&text, target);
    assert_eq!(got, format!("{HEADER}\n{}\n{}\n", summary(5), sample(19)));
}

#[test]
fn a_thinning_that_fails_drops_lines_and_does_not_read_the_file_again_for_a_while() {
    let dir = TempDir::new("profile-thin-fails");
    let mut run = RunFile::create(dir.path(), 100, HEADER, 600, 5).unwrap();
    for n in 0..30 {
        run.append(&sample(n)).ok();
    }
    // A directory where the thinned copy would be written fails the thinning for every user;
    // a read-only directory does not stop root, and the loop below would never end.
    let blocker = run
        .path()
        .with_file_name(format!("{}.thin.tmp", file_name_of(run.path())));
    fs::create_dir(&blocker).unwrap();
    let mut n = 100;
    while run.append(&sample(n)).is_ok() {
        n += 1;
        assert!(n < 1_000, "thinning never failed");
    }
    let before = run.size();
    assert_eq!(run.dropped(), 1);
    for k in 0..u64::from(THIN_RETRY_APPENDS) {
        assert!(run.append(&sample(n + 1 + k)).is_err());
    }
    assert_eq!(run.dropped(), u64::from(THIN_RETRY_APPENDS) + 1);
    assert_eq!(run.size(), before);
    // The wait is over: the next line tries again, and succeeds once the way is clear.
    fs::remove_dir(&blocker).unwrap();
    assert!(run.append(&sample(999)).is_ok());
    assert!(text(&run).trim_end().ends_with(&sample(999)));
    assert!(run.size() <= 600);
}

#[test]
fn a_file_that_cannot_be_written_any_more_drops_every_line() {
    let dir = TempDir::new("profile-broken");
    let mut run = RunFile::create(dir.path(), 100, HEADER, 1000, 5).unwrap();
    run.broken = true;
    assert!(run.append(&sample(1)).is_err());
    assert!(run.append(&sample(2)).is_err());
    assert_eq!(run.dropped(), 2);
    assert_eq!(text(&run), format!("{HEADER}\n"));
}

#[test]
fn stale_temp_files_of_an_interrupted_rewrite_are_removed_and_fresh_ones_are_not() {
    let dir = TempDir::new("profile-tmp");
    let old = dir.path().join("run-0000000001.jsonl.thin.tmp");
    let old2 = dir.path().join("run-0000000001.jsonl.4242.7.tmp");
    let fresh = dir.path().join("run-0000000002.jsonl.thin.tmp");
    let other = dir.path().join("notes.tmp");
    for p in [&old, &old2, &fresh, &other] {
        fs::write(p, "x").unwrap();
    }
    let long_ago = SystemTime::now() - STALE_TMP - Duration::from_secs(10);
    for p in [&old, &old2, &other] {
        let file = fs::File::options().write(true).open(p).unwrap();
        file.set_modified(long_ago).unwrap();
    }
    RunFile::create(dir.path(), 100, HEADER, 1000, 5).unwrap();
    assert!(!old.exists() && !old2.exists());
    assert!(fresh.exists());
    assert!(other.exists());
}

#[test]
fn thinning_leaves_no_temp_file_and_holds_a_few_bytes_a_line_not_the_file() {
    let dir = TempDir::new("profile-stream");
    let mut run = RunFile::create(dir.path(), 100, HEADER, 4_000, 5).unwrap();
    assert_eq!(run.thin_peak_bytes(), 0);
    for n in 0..200 {
        run.append(&sample(n)).unwrap();
    }
    let peak = run.thin_peak_bytes();
    assert!(peak > MAX_LINE, "{peak}");
    assert!(peak < MAX_LINE + 40_000, "{peak}");
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e == "tmp"))
        .collect();
    assert_eq!(leftovers, Vec::<String>::new());
}

#[test]
fn a_file_with_a_line_longer_than_any_of_ours_is_started_over() {
    let dir = TempDir::new("profile-long");
    let mut run = RunFile::create(dir.path(), 100, HEADER, 300_000, 5).unwrap();
    let long = "x".repeat(MAX_LINE + 5);
    fs::write(run.path(), format!("{HEADER}\n{long}\n")).unwrap();
    run.size = 300_000;
    run.append(&sample(1)).unwrap();
    assert_eq!(text(&run), format!("{HEADER}\n{}\n", sample(1)));
}

/// A sample at `s` seconds that read the CPU, the footprint, both or neither, all of one
/// length.
fn read_sample(s: u64, cpu: bool, footprint: bool) -> String {
    let cpu = if cpu { "cpu_us" } else { "cpu_no" };
    let footprint = if footprint { "footprint" } else { "footprin_" };
    format!(
        r#"{{"kind":"sample","t_ms":{},"{cpu}":1,"{footprint}":1}}"#,
        s * 1000
    )
}

/// The times in seconds of the lines of `text` that hold `member`.
fn times(text: &str, member: &str) -> Vec<u64> {
    text.lines()
        .filter(|l| l.contains(member))
        .filter_map(|l| {
            l.split_once(r#""t_ms":"#)?
                .1
                .split_once(',')?
                .0
                .parse::<u64>()
                .ok()
        })
        .map(|ms| ms / 1000)
        .collect()
}

/// A file of `n` one-second samples with a CPU reading every 10th and a footprint every 11th.
fn with_readings(n: u64) -> String {
    let mut text = format!("{HEADER}\n");
    for s in 0..n {
        text.push_str(&read_sample(s, s % 10 == 0, s % 11 == 0));
        text.push('\n');
    }
    text
}

#[test]
fn samples_with_a_reading_outlast_those_without() {
    let text = with_readings(2000);
    let got = thinned(&text, text.len() / 3);
    assert!(got.len() <= text.len() / 3);
    let old: Vec<u64> = (0..1700).filter(|s| s % 10 == 0).collect();
    let kept = times(&got, r#""cpu_us":"#);
    assert_eq!(
        kept.iter()
            .copied()
            .filter(|s| *s < 1700)
            .collect::<Vec<_>>(),
        old
    );
    assert_eq!(
        times(&got, r#""footprint":"#).len(),
        times(&text, r#""footprint":"#).len()
    );
}

#[test]
fn readings_that_must_go_are_spread_over_time_and_neither_sort_is_lost() {
    let text = with_readings(20_000);
    let target = text.len() / 20;
    let got = thinned(&text, target);
    assert!(
        got.len() <= target && got.len() > target * 9 / 10,
        "{}",
        got.len()
    );
    for member in [r#""cpu_us":"#, r#""footprint":"#] {
        let kept = times(&got, member);
        let old: Vec<u64> = kept.into_iter().filter(|s| *s < 19_000).collect();
        let widest = old.windows(2).map(|w| w[1] - w[0]).max().unwrap();
        assert!(old[0] < 100 && widest <= 100, "{member}: {widest}");
    }
}

#[test]
fn readings_go_oldest_first_and_only_as_many_as_needed() {
    let mut text = format!("{HEADER}\n");
    for s in 0..16 {
        text.push_str(&read_sample(s, true, false));
        text.push('\n');
    }
    let line = read_sample(10, true, false).len() + 1;
    // The last four lines are the newest and stay; one old reading has to go.
    let got = thinned(&text, text.len() - line + 5);
    let kept = times(&got, r#""cpu_us":"#);
    assert_eq!(kept, (0..16).filter(|s| *s != 1).collect::<Vec<u64>>());
}

#[test]
fn readings_alone_are_still_held_to_the_target() {
    let text = with_readings(100);
    let target = HEADER.len() + 1 + 3 * (read_sample(99, true, true).len() + 1);
    let got = thinned(&text, target);
    assert!(got.len() <= target, "{got}");
    assert!(got.starts_with(HEADER));
}
