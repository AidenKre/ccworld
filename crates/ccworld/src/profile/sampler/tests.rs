//! Tests for the sampler, run on a clock and a process of the test's own making: the fields of
//! a sample and their units, CPU use between readings, the rolling summary, the sampler's own
//! cost and what is taken away to leave the process's.

use super::*;
use crate::profile::counters::Context;
use crate::testutil::TempDir;
use ccworld_json::{Value, parse};
use ccworld_term::PresentStats;
use std::collections::VecDeque;
use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

mod app;
mod footprint;
mod memory;
mod summary;

/// The whole of a file the sampler wrote.
fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

/// Microseconds each call of the fake clock moves it on, so every timed stretch has a known
/// length.
const COST: u64 = 100;
const SECOND: u64 = 1_000_000;

pub(super) struct Rig {
    pub(super) dir: TempDir,
    pub(super) now: Arc<AtomicU64>,
    pub(super) counters: Arc<Counters>,
    pub(super) sampler: Sampler,
}

pub(super) struct Options {
    pub(super) readings: Vec<Option<Reading>>,
    pub(super) every: u64,
    pub(super) spawns: bool,
    pub(super) log_ns: Option<Arc<AtomicU64>>,
    pub(super) max_bytes: u64,
    pub(super) footprint: Option<FootprintSource>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            readings: Vec::new(),
            every: 1,
            spawns: false,
            log_ns: None,
            max_bytes: 4 << 20,
            footprint: None,
        }
    }
}

pub(super) fn reading(cpu_us: u64, rss: u64) -> Reading {
    Reading { cpu_us, rss }
}

pub(super) fn rig(options: Options) -> Rig {
    let dir = TempDir::new("profile-sampler");
    let now = Arc::new(AtomicU64::new(0));
    let clock_now = Arc::clone(&now);
    let script = Mutex::new(VecDeque::from(options.readings));
    let log_ns = options.log_ns;
    let env = Env {
        clock: Box::new(move || clock_now.fetch_add(COST, Ordering::SeqCst)),
        read: Box::new(move || script.lock().unwrap().pop_front().flatten()),
        source: if options.spawns { "ps" } else { "proc" },
        read_every: options.every,
        read_spawns: options.spawns,
        footprint: options.footprint,
        log_busy_ns: log_ns.map(|ns| -> Box<dyn Fn() -> u64 + Send> {
            Box::new(move || ns.load(Ordering::SeqCst))
        }),
    };
    let plan = Plan {
        dir: dir.path(),
        start_s: 1_700_000_000,
        interval_ms: 1000,
        max_bytes: options.max_bytes,
        keep: 50,
    };
    let counters = Arc::new(Counters::new());
    let sampler = Sampler::open(&plan, Arc::clone(&counters), env).unwrap();
    Rig {
        dir,
        now,
        counters,
        sampler,
    }
}

impl Rig {
    /// Takes the sample of second `second`.
    pub(super) fn step_at(&mut self, second: u64) {
        self.now.store(second * SECOND, Ordering::SeqCst);
        self.sampler.step();
    }

    /// Every line written so far, parsed.
    pub(super) fn lines(&self) -> Vec<Value> {
        let text = fs::read_to_string(self.sampler.path()).unwrap();
        text.lines().map(|l| parse(l).unwrap()).collect()
    }

    pub(super) fn of_kind(&self, kind: &str) -> Vec<Value> {
        let want = |v: &Value| v.get("kind").and_then(Value::as_str) == Some(kind);
        self.lines().into_iter().filter(want).collect()
    }
}

pub(super) fn num(line: &Value, name: &str) -> Option<u64> {
    line.get(name)?.as_u64()
}

pub(super) fn frame(rig: &Rig, phases: [u64; 4], bytes: u64, cells: u64) {
    let context = Context::default();
    rig.counters
        .record(phases, PresentStats { bytes, cells }, context);
}

#[test]
fn the_first_line_says_what_the_run_is_and_where_its_numbers_come_from() {
    let plain = rig(Options::default());
    let header = &plain.lines()[0];
    assert_eq!(header.get("kind").and_then(Value::as_str), Some("run"));
    assert_eq!(num(header, "format"), Some(1));
    assert_eq!(
        header.get("build").and_then(Value::as_str),
        Some(crate::build::BUILD)
    );
    assert_eq!(num(header, "start_s"), Some(1_700_000_000));
    assert_eq!(num(header, "interval_ms"), Some(1000));
    assert_eq!(num(header, "summary_every_s"), Some(60));
    assert_eq!(
        header.get("cpu_source").and_then(Value::as_str),
        Some("proc")
    );
    assert_eq!(num(header, "cpu_every_s"), Some(1));
    assert_eq!(header.get("debug").and_then(Value::as_bool), Some(false));
    let ps = rig_with_ps();
    let header = &ps.lines()[0];
    assert_eq!(header.get("cpu_source").and_then(Value::as_str), Some("ps"));
    assert_eq!(num(header, "cpu_every_s"), Some(5));
    let log = rig(Options {
        log_ns: Some(Arc::default()),
        ..Options::default()
    });
    assert_eq!(
        log.lines()[0].get("debug").and_then(Value::as_bool),
        Some(true)
    );
}

fn rig_with_ps() -> Rig {
    rig(Options {
        every: 5,
        spawns: true,
        ..Options::default()
    })
}

#[test]
fn a_sample_carries_the_frames_the_phases_the_terminal_and_the_workflow() {
    let mut rig = rig(Options {
        readings: vec![Some(reading(2_500_000, 31_000_000))],
        ..Options::default()
    });
    frame(&rig, [100, 20, 300, 40], 1_000, 10);
    let context = Context {
        ships: 7,
        keeper: true,
        cols: 272,
        rows: 80,
        zoom: 1,
        working: 4,
        waiting: 2,
    };
    rig.counters.record(
        [300, 40, 100, 20],
        PresentStats {
            bytes: 500,
            cells: 6,
        },
        context,
    );
    rig.counters.set_token_table(true);
    rig.step_at(7);
    let sample = &rig.of_kind("sample")[0];
    let n = |name| num(sample, name);
    assert_eq!(n("t_ms"), Some(7_000));
    assert_eq!((n("cpu_us"), n("rss")), (Some(2_500_000), Some(31_000_000)));
    assert_eq!(n("cpu_pct_x100"), None);
    assert_eq!(
        (n("frames"), n("bytes"), n("cells")),
        (Some(2), Some(1_500), Some(16))
    );
    assert_eq!(
        (n("frame_mean_us"), n("frame_max_us")),
        (Some(460), Some(460))
    );
    assert_eq!(
        (n("poll_mean_us"), n("poll_max_us")),
        (Some(200), Some(300))
    );
    assert_eq!(
        (n("notify_mean_us"), n("notify_max_us")),
        (Some(30), Some(40))
    );
    assert_eq!(
        (n("compose_mean_us"), n("compose_max_us")),
        (Some(200), Some(300))
    );
    assert_eq!(
        (n("present_mean_us"), n("present_max_us")),
        (Some(30), Some(40))
    );
    assert_eq!(
        (n("ships"), n("working"), n("waiting")),
        (Some(7), Some(4), Some(2))
    );
    assert_eq!(
        (n("cols"), n("rows"), n("zoom")),
        (Some(272), Some(80), Some(1))
    );
    assert_eq!(sample.get("keeper").and_then(Value::as_bool), Some(true));
    assert_eq!(
        sample.get("token_table").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        sample.get("token_worker_busy").and_then(Value::as_bool),
        Some(false)
    );
    assert!(n("self_wall_us").is_some() && n("self_rss_est").is_some());
    assert_eq!(n("log_busy_us"), None);
}

#[test]
fn a_sample_says_how_many_ticks_drew_nothing_because_the_picture_was_hidden() {
    let mut rig = rig(Options::default());
    frame(&rig, [10, 10, 10, 10], 100, 1);
    rig.step_at(1);
    for _ in 0..4 {
        rig.counters.record_hidden(Context::default());
    }
    rig.step_at(2);
    rig.step_at(3);
    let hidden: Vec<Option<u64>> = rig
        .of_kind("sample")
        .iter()
        .map(|s| num(s, "hidden_ticks"))
        .collect();
    assert_eq!(hidden, [Some(0), Some(4), Some(0)]);
    assert_eq!(num(&rig.of_kind("sample")[1], "frames"), Some(0));
}

#[test]
fn a_quiet_second_has_zero_frames_and_zero_means() {
    let mut rig = rig(Options::default());
    rig.step_at(1);
    let sample = &rig.of_kind("sample")[0];
    for name in [
        "frames",
        "bytes",
        "cells",
        "frame_mean_us",
        "frame_max_us",
        "poll_mean_us",
    ] {
        assert_eq!(num(sample, name), Some(0), "{name}");
    }
    assert_eq!(num(sample, "cpu_us"), None);
}

#[test]
fn cpu_use_is_the_cpu_time_between_two_readings_over_the_time_between_them() {
    let mut rig = rig(Options {
        readings: vec![
            Some(reading(100_000, 10)),
            Some(reading(120_000, 10)),
            Some(reading(120_000, 10)),
            Some(reading(620_000, 10)),
        ],
        ..Options::default()
    });
    for second in 1..=4 {
        rig.step_at(second);
    }
    let pct: Vec<Option<u64>> = rig
        .of_kind("sample")
        .iter()
        .map(|s| num(s, "cpu_pct_x100"))
        .collect();
    // 20 ms of CPU in a second is 2.00%; none is 0; half a second is 50.00%.
    assert_eq!(pct, [None, Some(200), Some(0), Some(5_000)]);
}

#[test]
fn a_reading_that_goes_backwards_gives_no_percent_and_the_next_is_measured_from_it() {
    let mut rig = rig(Options {
        readings: vec![
            Some(reading(500_000, 10)),
            Some(reading(400_000, 10)),
            Some(reading(430_000, 10)),
        ],
        ..Options::default()
    });
    for second in 1..=3 {
        rig.step_at(second);
    }
    let pct: Vec<Option<u64>> = rig
        .of_kind("sample")
        .iter()
        .map(|s| num(s, "cpu_pct_x100"))
        .collect();
    assert_eq!(pct, [None, None, Some(300)]);
    rig.sampler.finish();
    let summary = &rig.of_kind("summary")[0];
    // The span starts over at the reading that went back: one second, 30 ms.
    assert_eq!(num(summary, "span_us"), Some(SECOND));
    assert_eq!(num(summary, "cpu_us"), Some(30_000));
    assert_eq!(num(summary, "cpu_mean_pct_x100"), Some(300));
}

#[test]
fn a_reading_that_could_not_be_made_leaves_the_sample_without_cpu_or_memory() {
    let mut rig = rig(Options {
        readings: vec![Some(reading(10, 10)), None, Some(reading(20, 10))],
        ..Options::default()
    });
    for second in 1..=3 {
        rig.step_at(second);
    }
    let samples = rig.of_kind("sample");
    assert_eq!(num(&samples[1], "cpu_us"), None);
    assert_eq!(num(&samples[1], "rss"), None);
    assert_eq!(num(&samples[2], "cpu_us"), Some(20));
    assert_eq!(num(&samples[2], "cpu_pct_x100"), Some(0));
    // The reading at second 2 failed, so the figure at second 3 is averaged over two seconds.
    assert_eq!(num(&samples[0], "cpu_window_s"), None);
    assert_eq!(num(&samples[1], "cpu_window_s"), None);
    assert_eq!(num(&samples[2], "cpu_window_s"), Some(2));
}

#[test]
fn with_ps_only_every_fifth_sample_has_a_reading_and_none_repeats_a_stale_one() {
    let readings = (0..4)
        .map(|i| Some(reading(i * 50_000, 1_000 + i)))
        .collect();
    let mut rig = rig(Options {
        readings,
        every: 5,
        spawns: true,
        ..Options::default()
    });
    for second in 1..=16 {
        rig.step_at(second);
    }
    let samples = rig.of_kind("sample");
    let with_cpu: Vec<usize> = (0..samples.len())
        .filter(|i| num(&samples[*i], "cpu_us").is_some())
        .collect();
    assert_eq!(with_cpu, [0, 5, 10, 15]);
    for i in [1, 2, 3, 4, 6] {
        assert_eq!(num(&samples[i], "rss"), None);
        assert_eq!(num(&samples[i], "cpu_pct_x100"), None);
    }
    // 50 ms over the five seconds between readings is 1.00%.
    assert_eq!(num(&samples[5], "cpu_pct_x100"), Some(100));
    assert_eq!(num(&samples[15], "cpu_pct_x100"), Some(100));
    assert_eq!(num(&samples[0], "cpu_window_s"), None);
    assert_eq!(num(&samples[5], "cpu_window_s"), Some(5));
    assert_eq!(num(&samples[1], "cpu_window_s"), None);
}

#[test]
fn a_rolling_summary_is_written_after_sixty_seconds_without_any_clean_exit() {
    let mut rig = rig(Options::default());
    for second in 1..=59 {
        rig.step_at(second);
    }
    assert_eq!(rig.of_kind("summary").len(), 0);
    rig.step_at(60);
    let summaries = rig.of_kind("summary");
    assert_eq!(summaries.len(), 1);
    assert_eq!(
        summaries[0].get("final").and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(summaries[0].get("ended"), None);
    assert_eq!(num(&summaries[0], "samples"), Some(60));
    // The run is killed here: nothing more is written, and the summary is on disk.
    let last = rig.lines().pop().unwrap();
    assert_eq!(last.get("kind").and_then(Value::as_str), Some("summary"));
    for second in 61..=119 {
        rig.step_at(second);
    }
    assert_eq!(rig.of_kind("summary").len(), 1);
    rig.step_at(120);
    let summaries = rig.of_kind("summary");
    assert_eq!(summaries.len(), 2);
    assert_eq!(num(&summaries[1], "samples"), Some(120));
}

#[test]
fn the_final_summary_is_marked_and_comes_last() {
    let mut rig = rig(Options::default());
    rig.step_at(1);
    rig.sampler.finish();
    let lines = rig.lines();
    let last = lines.last().unwrap();
    assert_eq!(last.get("kind").and_then(Value::as_str), Some("summary"));
    assert_eq!(last.get("final").and_then(Value::as_bool), Some(true));
    assert_eq!(num(last, "t_ms"), Some(1_000));
    assert_eq!(last.get("ended").and_then(Value::as_str), Some("quit"));
}

/// The numbers a line holds, for the cross-checks.
pub(super) fn all(samples: &[Value], name: &str) -> Vec<u64> {
    samples.iter().filter_map(|s| num(s, name)).collect()
}
