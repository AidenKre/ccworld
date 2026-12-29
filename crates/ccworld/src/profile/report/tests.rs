//! Tests for reading stored runs into a report: choosing runs, skipping runs with no samples,
//! the ship-count and activity groups, and what the fixtures here write (hand-made run files).

use super::*;
use crate::testutil::TempDir;
use std::fmt::Write as _;
use std::fs;

mod drawn;
mod hidden;
mod long;
mod select;
mod sizes;
mod totals;
mod writes;

/// The members of a sample line a test cares about; the rest is zero or absent.
#[derive(Clone, Debug, Default)]
pub(super) struct S {
    pub t_ms: u64,
    pub cpu: Option<(u64, u64)>,
    pub rss: Option<u64>,
    pub frames: u64,
    pub bytes: u64,
    pub fmean: u64,
    pub ships: u64,
    pub working: u64,
    pub self_wall: u64,
    pub est: u64,
    pub log: Option<u64>,
    /// Ticks that drew nothing; the member is left out when it is `None`, as in an old run.
    pub hidden: Option<u64>,
    pub footprint: Option<u64>,
    /// Columns and rows; both members are left out when it is `None`.
    pub size: Option<(u64, u64)>,
}

impl S {
    /// A one-frame sample at `t_ms`.
    pub fn at(t_ms: u64) -> S {
        S {
            t_ms,
            frames: 1,
            ..S::default()
        }
    }

    pub fn line(&self) -> String {
        let mut text = format!(r#"{{"kind":"sample","t_ms":{}"#, self.t_ms);
        if let Some((pct, window)) = self.cpu {
            write!(
                text,
                r#","cpu_us":1,"cpu_pct_x100":{pct},"cpu_window_s":{window}"#
            )
            .ok();
        }
        if let Some(rss) = self.rss {
            write!(text, r#","rss":{rss}"#).ok();
        }
        write!(text, r#","frames":{},"bytes":{},"frame_mean_us":{},"poll_mean_us":0,"notify_mean_us":0,"compose_mean_us":0,"present_mean_us":0,"ships":{},"working":{},"self_wall_us":{},"self_rss_est":{}"#,
            self.frames, self.bytes, self.fmean, self.ships, self.working, self.self_wall, self.est
        ).ok();
        if let Some(ticks) = self.hidden {
            write!(text, r#","hidden_ticks":{ticks}"#).ok();
        }
        if let Some((cols, rows)) = self.size {
            write!(text, r#","cols":{cols},"rows":{rows}"#).ok();
        }
        if let Some(bytes) = self.footprint {
            write!(text, r#","footprint":{bytes}"#).ok();
        }
        if let Some(log) = self.log {
            write!(text, r#","log_busy_us":{log}"#).ok();
        }
        text + "}"
    }
}

/// The first line of a run.
pub(super) fn header(start_s: u64, interval_ms: u64) -> String {
    format!(
        r#"{{"kind":"run","format":1,"ccworld":"0.0.0","start_s":{start_s},"interval_ms":{interval_ms},"cpu_source":"proc","cpu_every_s":1,"debug":false}}"#
    )
}

/// A rolling or final summary line.
pub(super) fn summary(frames: u64, p99: u64) -> String {
    format!(r#"{{"kind":"summary","final":false,"frames":{frames},"frame_p99_us":{p99}}}"#)
}

/// Writes a run file named for `start_s` with `lines`; returns the profile directory.
pub(super) fn write_run(dir: &TempDir, start_s: u64, lines: &[String]) {
    let name = format!("profile/run-{start_s:010}.jsonl");
    dir.write(&name, &(lines.join("\n") + "\n"));
}

/// A run of one-second samples at `t = 1000, 2000, ...` made by `make(index)`.
pub(super) fn seconds(start_s: u64, n: u64, make: impl Fn(&mut S, u64)) -> Vec<String> {
    let mut lines = vec![header(start_s, 1000)];
    for i in 1..=n {
        let mut s = S::at(i * 1000);
        make(&mut s, i);
        lines.push(s.line());
    }
    lines
}

#[test]
fn the_report_names_the_build_of_each_run_and_says_unknown_for_an_old_one() {
    let dir = TempDir::new("report-builds");
    let mut named = seconds(100, 2, |_, _| {});
    named[0] = r#"{"kind":"run","format":1,"build":"abc1234","start_s":100,"interval_ms":1000}"#
        .to_string();
    write_run(&dir, 100, &named);
    write_run(&dir, 200, &seconds(200, 2, |_, _| {}));
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    let got: Vec<(&str, &str)> = report
        .run_builds
        .iter()
        .map(|r| (r.file.as_str(), r.build.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("run-0000000100.jsonl", "abc1234"),
            ("run-0000000200.jsonl", "unknown"),
        ]
    );
    let text = render::text(&report);
    assert!(text.contains("run-0000000100.jsonl  abc1234\n"), "{text}");
    assert!(text.contains("run-0000000200.jsonl  unknown\n"), "{text}");
}

fn profile_dir(dir: &TempDir) -> std::path::PathBuf {
    dir.path().join("profile")
}

#[test]
fn no_directory_and_an_empty_one_have_no_report() {
    let dir = TempDir::new("report-none");
    assert_eq!(build(&profile_dir(&dir), Select::All, 0), None);
    fs::create_dir(profile_dir(&dir)).unwrap();
    assert_eq!(build(&profile_dir(&dir), Select::All, 0), None);
}

#[test]
fn one_run_adds_up_every_figure() {
    let dir = TempDir::new("report-one");
    let mut lines = seconds(100, 4, |s, i| {
        s.cpu = Some((i * 100, 1));
        s.rss = Some(i * 1_000_000);
        s.bytes = 1000 * i;
        s.fmean = 1000 * i;
        s.self_wall = 10_000;
        s.est = 500_000;
    });
    lines.push(summary(4, 7000));
    write_run(&dir, 100, &lines);
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!((report.runs, report.skipped), (1, 0));
    let a = &report.all;
    assert_eq!(a.time_ms, 4000);
    // 1% to 4%, one second each.
    assert_eq!((a.cpu_mean, a.cpu_max), (Some(250), Some(400)));
    // 10 ms of the sampler in a one second window is 1%.
    assert_eq!(a.cpu_own, Some(100));
    assert_eq!((a.cpu_mean_wo, a.cpu_max_wo), (Some(150), Some(300)));
    assert_eq!((a.cpu_p95, a.cpu_p95_wo), (Some(400), Some(300)));
    assert_eq!((a.rss_mean, a.rss_peak), (Some(2_500_000), Some(4_000_000)));
    assert_eq!(
        (a.rss_mean_wo, a.rss_peak_wo),
        (Some(2_000_000), Some(3_500_000))
    );
    assert_eq!(a.rss_own, Some(500_000));
    assert_eq!(a.frame_mean_us, Some(2500));
    // 10 000 bytes in 4 frames.
    assert_eq!(a.bytes_per_frame, Some(2500));
    assert_eq!(a.bytes_per_s, Some(2500));
    assert_eq!(report.frame_p99_us, Some(7000));
}

#[test]
fn runs_count_for_their_duration() {
    let dir = TempDir::new("report-several");
    write_run(&dir, 100, &seconds(100, 2, |s, _| s.cpu = Some((100, 1))));
    write_run(&dir, 200, &seconds(200, 4, |s, _| s.cpu = Some((400, 1))));
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!(report.runs, 2);
    assert_eq!(report.all.time_ms, 6000);
    // (2 x 1% + 4 x 4%) / 6 s
    assert_eq!(report.all.cpu_mean, Some(300));
}

#[test]
fn the_worst_p99_of_any_run_stands_for_all() {
    let dir = TempDir::new("report-p99");
    let mut a = seconds(100, 1, |_, _| {});
    a.push(summary(1, 2000));
    let mut b = seconds(200, 1, |_, _| {});
    b.push(summary(1, 9000));
    b.push(summary(1, 4000));
    write_run(&dir, 100, &a);
    write_run(&dir, 200, &b);
    assert_eq!(
        build(&profile_dir(&dir), Select::All, 0)
            .unwrap()
            .frame_p99_us,
        Some(4000)
    );
}

#[test]
fn a_run_killed_before_any_summary_still_counts_but_has_no_p99() {
    let dir = TempDir::new("report-killed");
    write_run(&dir, 100, &seconds(100, 3, |s, _| s.fmean = 500));
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!(report.all.time_ms, 3000);
    assert_eq!(report.all.frame_mean_us, Some(500));
    assert_eq!(report.frame_p99_us, None);
}

#[test]
fn a_truncated_last_line_is_dropped_and_the_rest_counts() {
    let dir = TempDir::new("report-cut");
    let mut lines = seconds(100, 2, |s, _| s.fmean = 800);
    let whole = S::at(3000).line();
    lines.push(whole.chars().take(whole.len() - 20).collect());
    write_run(&dir, 100, &lines);
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!((report.all.time_ms, report.skipped), (2000, 0));
}

#[test]
fn runs_with_no_samples_are_skipped_and_counted() {
    let dir = TempDir::new("report-skip");
    write_run(&dir, 100, &[header(100, 1000)]);
    write_run(&dir, 200, &[]);
    write_run(&dir, 300, &seconds(300, 1, |_, _| {}));
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!(
        (report.runs, report.skipped, report.all.time_ms),
        (1, 2, 1000)
    );
    let only_empty = TempDir::new("report-skip-all");
    write_run(&only_empty, 100, &[header(100, 1000)]);
    let report = build(&profile_dir(&only_empty), Select::All, 0).unwrap();
    assert_eq!((report.runs, report.skipped, report.all.time_ms), (0, 1, 0));
    assert_eq!(report.all.cpu_mean, None);
}

#[test]
fn ship_counts_fall_in_buckets_at_their_edges() {
    let dir = TempDir::new("report-buckets");
    let ships = [0, 1, 3, 4, 8, 9];
    let working = [0, 0, 0, 1, 0, 2];
    write_run(
        &dir,
        100,
        &seconds(100, 6, |s, i| {
            let at = usize::try_from(i - 1).unwrap();
            s.ships = ships[at];
            s.working = working[at];
            s.fmean = ships[at] * 100 + 50;
        }),
    );
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    let means = report.buckets.clone().map(|b| (b.time_ms, b.frame_mean_us));
    assert_eq!(
        means,
        [
            (1000, Some(50)),
            (2000, Some(250)),
            (2000, Some(650)),
            (1000, Some(950))
        ]
    );
    // Busy is at least one working: the 4 and 9 ship samples.
    let states = report.states.clone().map(|b| (b.time_ms, b.frame_mean_us));
    assert_eq!(states, [(4000, Some(350)), (2000, Some(700))]);
}

/// The report as it was made when every run was read before any was added up.
fn all_runs_at_once(dir: &TempDir) -> Report {
    let picked = files::list(&profile_dir(dir));
    let read_back: Vec<(String, read::Run)> = picked
        .iter()
        .filter_map(|p| {
            let run = read::load(p)?;
            let file = p.file_name()?.to_string_lossy().into_owned();
            Some((file, run))
        })
        .collect();
    let run_builds = read_back
        .iter()
        .map(|(file, run)| RunBuild {
            file: file.clone(),
            build: run.build.clone(),
        })
        .collect();
    let loaded: Vec<&read::Run> = read_back.iter().map(|(_, run)| run).collect();
    let mut tally = super::sizes::Tally::default();
    for run in &loaded {
        tally.add_run(&run.samples);
    }
    let mut all = figures::Acc::default();
    let mut buckets: [figures::Acc; 4] = Default::default();
    let mut states: [figures::Acc; 2] = Default::default();
    let mut visibility: [figures::Acc; 2] = Default::default();
    let mut drawn = figures::Acc::default();
    let mut undated_ms = 0;
    for sample in loaded.iter().flat_map(|r| &r.samples) {
        all.add(sample);
        buckets[bucket_of(sample.ships)].add(sample);
        states[usize::from(sample.working > 0)].add(sample);
        visibility[usize::from(sample.hidden)].add(sample);
        if !sample.counted {
            undated_ms += sample.dt_ms;
        } else if !sample.hidden {
            drawn.add(sample);
        }
    }
    let mut writes = Writes::default();
    for run in &loaded {
        writes.add(run.writes);
    }
    Report {
        runs: loaded.len() as u64,
        skipped: (picked.len() - loaded.len()) as u64,
        all: all.stats(),
        from_totals: 0,
        buckets: buckets.map(|a| a.stats()),
        states: states.map(|a| a.stats()),
        visibility: visibility.map(|a| a.stats()),
        drawn: drawn.stats(),
        undated_ms,
        frame_p99_us: loaded.iter().filter_map(|r| r.frame_p99_us).max(),
        writes,
        sizes: tally.sizes(),
        run_builds,
    }
}

#[test]
fn adding_each_run_as_it_is_read_gives_what_adding_them_all_together_gives() {
    let dir = TempDir::new("report-streamed");
    let busy = |s: &mut S, i: u64| {
        s.cpu = Some((100 * i, 1));
        s.rss = Some(1_000_000 * i);
        s.bytes = 700 * i;
        s.fmean = 300 + i;
        s.ships = i * 3;
        s.working = i % 2;
        s.size = Some((80 + i % 3, 24));
        s.self_wall = 5_000;
        s.est = 100_000;
    };
    let mut first = seconds(100, 5, busy);
    first.push(summary(5, 9000));
    write_run(&dir, 100, &first);
    let mut second = seconds(200, 7, |s, i| busy(s, 8 - i));
    second.push(summary(7, 12_000));
    write_run(&dir, 200, &second);
    write_run(&dir, 300, &[header(300, 1000)]);
    write_run(&dir, 400, &seconds(400, 3, busy));
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!(report, all_runs_at_once(&dir));
    assert_eq!((report.runs, report.skipped), (3, 1));
    assert_eq!(report.frame_p99_us, Some(12_000));
    assert_eq!(report.all.time_ms, 15_000);
}
