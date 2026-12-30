//! Tests that a long run keeps its true figures after its file has been thinned many times:
//! the real sampler runs on a clock and a process of the test's own, with a busy stretch in the
//! old part of the run and a cap small enough to thin it over and over.

use super::*;
use crate::profile::counters::Counters;
use crate::profile::process::Reading;
use crate::profile::sampler::{Env, FootprintSource, Plan, Sampler};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const SECOND: u64 = 1_000_000;
/// The run's length in seconds.
const RUN_S: u64 = 6000;
/// The busy stretch, in seconds since the start.
const BUSY: std::ops::Range<u64> = 600..1800;
/// The busy stretch is a fifth of the run at 5% of a core and the rest 0.5%.
const TRUE_MEAN: u64 = 140;
/// The footprint while busy and otherwise: the mean over the run is a fifth of the way up.
const HELD: (u64, u64) = (18_000_000, 8_000_000);
/// The same for resident memory.
const RESIDENT: (u64, u64) = (30_000_000, 20_000_000);

/// CPU time used by second `s` of the run.
fn cpu_at(s: u64) -> u64 {
    let busy = s.clamp(BUSY.start, BUSY.end) - BUSY.start;
    busy * 50_000 + (s - busy) * 5_000
}

/// Runs the sampler for [`RUN_S`] seconds with `ps`'s spacing and returns its directory and the
/// run file.
fn long_run(name: &str, finish: bool) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new(name);
    fs::create_dir(profile_dir(&dir)).unwrap();
    let now = Arc::new(AtomicU64::new(0));
    let [clock, read, held] = [(); 3].map(|()| Arc::clone(&now));
    let second = |t: &AtomicU64| t.load(Ordering::SeqCst) / SECOND;
    let env = Env {
        clock: Box::new(move || clock.load(Ordering::SeqCst)),
        read: Box::new(move || {
            let s = second(&read);
            let rss = if BUSY.contains(&s) {
                RESIDENT.0
            } else {
                RESIDENT.1
            };
            Some(Reading {
                cpu_us: cpu_at(s),
                rss,
            })
        }),
        source: "ps",
        read_every: 10,
        read_spawns: true,
        footprint: Some(FootprintSource {
            read: Box::new(move || {
                Some(if BUSY.contains(&second(&held)) {
                    HELD.0
                } else {
                    HELD.1
                })
            }),
            every: 11,
            spawns: true,
        }),
        log_busy_ns: None,
    };
    let plan = Plan {
        dir: &profile_dir(&dir),
        start_s: 100,
        interval_ms: 1000,
        max_bytes: 96 * 1024,
        keep: 50,
    };
    let mut sampler = Sampler::open(&plan, Arc::new(Counters::new()), env).unwrap();
    for s in 1..=RUN_S {
        now.store(s * SECOND, Ordering::SeqCst);
        sampler.step();
    }
    if finish {
        sampler.finish();
    }
    let path = sampler.path().to_path_buf();
    (dir, path)
}

fn whole(path: &std::path::Path) -> String {
    crate::sys::read_capped(path, 1 << 20).unwrap().unwrap()
}

/// Takes the summaries out of a run file, as for a run that never wrote one.
fn without_summaries(path: &std::path::Path) {
    let text = whole(path);
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with(r#"{"kind":"summary""#))
        .collect();
    fs::write(path, kept.join("\n") + "\n").unwrap();
}

fn close(got: Option<u64>, want: u64, within: u64) {
    let got = got.unwrap();
    assert!(got.abs_diff(want) <= within, "{got}, not {want}");
}

#[test]
fn the_cpu_mean_of_a_thinned_long_run_is_that_of_the_whole_run() {
    let (dir, _) = long_run("report-long-totals", true);
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    close(report.all.cpu_mean, TRUE_MEAN, 1);
    close(report.all.cpu_mean_wo, TRUE_MEAN, 2);
    // Exact resident figures come from the same totals.
    close(report.all.rss_mean, 22_000_000, 50_000);
    assert_eq!(report.all.rss_peak, Some(RESIDENT.0));
}

#[test]
fn thinning_keeps_readings_in_old_hours_so_the_samples_alone_still_tell_the_truth() {
    let (dir, path) = long_run("report-long-samples", true);
    without_summaries(&path);
    let text = whole(&path);
    for member in [r#""cpu_us":"#, r#""footprint":"#] {
        let at: Vec<u64> = text
            .lines()
            .filter(|l| l.contains(member))
            .filter_map(|l| {
                l.split_once(r#""t_ms":"#)?
                    .1
                    .split_once(',')?
                    .0
                    .parse()
                    .ok()
            })
            .collect();
        let widest = at.windows(2).map(|w| w[1] - w[0]).max().unwrap();
        assert!(at[0] <= 100_000 && widest <= 300_000, "{member}: {at:?}");
    }
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    close(report.all.cpu_mean, TRUE_MEAN, 15);
    close(report.all.footprint_mean, 10_000_000, 700_000);
    close(report.all.rss_mean, 22_000_000, 700_000);
}
