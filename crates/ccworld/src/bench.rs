//! The `bench` subcommand: measures frame cost against the budgets.
//!
//! Paints frames of a synthetic fleet, diffs them and times JSON parsing. This module and the
//! modules under it are the only ones that read the clock to measure; results are integers
//! (microseconds, cells, bytes).
//!
//! Must not know: terminal bytes beyond their count.

use crate::ui::text::LocalTime;
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

use ccworld_term::diff::{diff, diff_cells};
use ccworld_term::graphics::Layer;
use ccworld_term::{Caps, Frame};

use crate::bench::figure::{Figure, Plan, Unit};
use crate::bench::scenario::Scenario;
use crate::bench::schedule::{Cost, Schedule};
use crate::model::types::{Activity, BlockReason, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::world::snowfall::Snow;

pub mod budget;
pub mod carried;
pub mod commands_cost;
pub mod figure;
pub mod gauge;
pub mod jobs;
pub mod live;
pub mod parts;
pub mod scenario;
pub mod schedule;
pub mod sizes;
pub mod snow;

pub(crate) mod full;

#[cfg(test)]
mod tests;

/// Window width the benchmark paints.
const COLS: u16 = 272;
/// Window height the benchmark paints.
const ROWS: u16 = 80;
/// Animation step between frames, matching the 200 ms tick.
const STEP_MS: u64 = 200;
/// Frames composed before the recorded ones, while the fleet sails in (6 s: past
/// `STARTUP_SAIL_MAX_MS` plus the four ticks its routes take). The budgets are for the steady
/// state; these frames get a line of their own.
const STARTUP_FRAMES: u32 = 30;
/// Fixed "now" of the synthetic fleet, in milliseconds since the epoch.
const NOW_MS: u64 = 1_700_000_000_000;
/// Size the big JSON line must reach, in bytes.
const BIG_BYTES: usize = 4 * 1024 * 1024;
/// Number of lines in the many-small-lines parse test.
const SMALL_LINES: usize = 10_000;
/// Target length of one small line, in bytes.
const SMALL_LEN: usize = 320;

/// Summary of one series of samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Arithmetic mean, rounded down.
    pub mean: u64,
    /// 95th percentile, nearest rank.
    pub p95: u64,
    /// 99th percentile, nearest rank.
    pub p99: u64,
    /// Largest sample.
    pub max: u64,
}

/// Everything one benchmark run measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BenchReport {
    /// Frames painted.
    pub frames: u32,
    /// Compose + diff time per frame, in microseconds.
    pub frame_us: Stats,
    /// Cells written per frame.
    pub changed_cells: Stats,
    /// Bytes written per frame.
    pub bytes: Stats,
    /// Time to parse the 4 MiB line, in microseconds.
    pub json_big_us: u64,
    /// Time to parse all small lines, in microseconds.
    pub json_small_us: u64,
    /// Compose + diff time per start-up frame, in microseconds; not in `frame_us`.
    pub startup_frame_us: Stats,
    /// Cells written per start-up frame; not in `changed_cells`.
    pub startup_cells: Stats,
    /// Bytes written per start-up frame; not in `bytes`.
    pub startup_bytes: Stats,
    /// A figure for every number the report prints.
    pub figures: Vec<Figure>,
}

/// Mean and nearest-rank percentiles of `samples` (sorted in place); zeros when empty.
pub fn stats(samples: &mut [u64]) -> Stats {
    if samples.is_empty() {
        return Stats::default();
    }
    samples.sort_unstable();
    let n = samples.len();
    let rank = |p: usize| samples[(n * p).div_ceil(100).max(1) - 1];
    let sum: u128 = samples.iter().map(|&s| u128::from(s)).sum();
    Stats {
        mean: u64::try_from(sum / n as u128).unwrap_or(u64::MAX),
        p95: rank(95),
        p99: rank(99),
        max: samples[n - 1],
    }
}

/// A fleet of 12: 4 working, 2 blocked, 2 done, 1 error, 3 anchored; unique ids and pids.
pub fn synthetic_fleet(now_ms: u64) -> FleetView {
    let activities = (0..12).map(|i| match i {
        0..=3 => Activity::Working,
        4..=5 => Activity::Blocked {
            reason: BlockReason::Permission {
                tool: "Bash".to_string(),
            },
            since_ms: now_ms - 30_000,
        },
        6..=7 => Activity::Done {
            since_ms: now_ms - 60_000,
        },
        8 => Activity::Error {
            message: "request failed".to_string(),
            since_ms: now_ms - 90_000,
        },
        _ => Activity::Anchored {
            since_ms: now_ms - 600_000,
        },
    });
    let ships = activities
        .enumerate()
        .map(|(i, activity)| {
            let n = u32::try_from(i).unwrap_or(0);
            Session {
                id: format!("bench-session-{i:02}"),
                pid: 1000 + n,
                cwd: PathBuf::from(format!("/work/project-{i}")),
                name: format!("project-{i}"),
                activity,
                model: Some("opus".to_string()),
                branch: Some("main".to_string()),
                context: None,
                tokens_per_min: (40 + n) * 60,
                subagents: u32::from(n % 3 == 0),
                turn_started_ms: Some(now_ms - 20_000),
                doing: Some("editing a file".to_string()),
                usage_share_pct: Some(8),
                hooks_seen: true,
                compaction: None,
                cache: None,
            }
        })
        .collect();
    FleetView {
        ships,
        hidden: BTreeSet::new(),
        total: 12,
        keeper: None,
        keeper_adopted: false,
        usage: None,
        plan_limit: None,
        hooks_installed: true,
    }
}

/// One JSON line of about 4 MiB, mostly escaped string content.
pub fn big_json_line() -> String {
    let chunk = "line one\\nline \\\"two\\\" caf\\u00e9 tab\\there \\\\ end ";
    let mut s = String::with_capacity(BIG_BYTES + 64);
    s.push_str("{\"type\":\"user\",\"text\":\"");
    while s.len() < BIG_BYTES {
        s.push_str(chunk);
    }
    s.push_str("\"}");
    s
}

/// 10,000 assistant-like JSON lines of about 320 bytes each.
pub fn small_json_lines() -> Vec<String> {
    (0..SMALL_LINES)
        .map(|i| {
            let head = format!(
                "{{\"type\":\"assistant\",\"uuid\":\"u-{i}\",\"message\":{{\"role\":\"assistant\",\"model\":\"opus\",\"usage\":{{\"input_tokens\":{i},\"output_tokens\":7}},\"content\":[{{\"type\":\"text\",\"text\":\""
            );
            let tail = "\"}]}}";
            let pad = SMALL_LEN.saturating_sub(head.len() + tail.len());
            format!("{head}{}{tail}", "x".repeat(pad))
        })
        .collect()
}

/// One frame's measurements: microseconds, cells written, bytes written.
type Sample = (u64, u64, u64);

/// Animation clock and wall clock, in milliseconds, of frame `i`.
fn tick_times(i: u32) -> (u64, u64) {
    let t_ms = u64::from(i) * STEP_MS;
    (t_ms, NOW_MS + t_ms)
}

/// The fleet a benchmark paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// The 12 ships of `synthetic_fleet`.
    Basic,
    /// Every effect at once: catch, dories, fire, frost, ice, the alarm and a voyage.
    Full,
}

/// Paints `frames` frames of the basic fleet.
#[cfg(test)]
fn measure(frames: u32) -> Vec<Sample> {
    measure_profile(frames, Profile::Basic)
}

/// Paints `frames` frames of `profile`'s fleet at 5 a second.
#[cfg(test)]
fn measure_profile(frames: u32, profile: Profile) -> Vec<Sample> {
    measure_at(frames, Scenario::of(profile, COLS, ROWS, Schedule::Fps5))
}

/// Hands `frame` the index and input of every frame of `ticks` ticks of `scenario`. The full
/// fleet's last ship turns blocked as the recorded frames begin, so it sails to the pier while
/// they are timed.
fn each_input(ticks: u32, scenario: Scenario, mut frame: impl FnMut(u32, &ComposeInput)) {
    let (before, after) = (scenario.view(false), scenario.view(true));
    let schedule = scenario.schedule;
    let per_period = schedule.frames_per_period();
    for i in 0..ticks * per_period {
        let (t_ms, now_ms) = schedule.instant(i);
        let startup = i < STARTUP_FRAMES * per_period;
        let input = ComposeInput {
            view: if startup { &before } else { &after },
            selected: None,
            rename: None,
            notices: &[],
            now_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            // The ice of the share used, as when the costs in CONSTRAINTS.md were measured.
            ice_start: 0,
        };
        frame(i, &input);
    }
}

/// What every frame is diffed for.
const CAPS: Caps = Caps { text_scale: true };
/// The cell the pictures over a bench frame are built for, in device pixels: 680 x 200 cells in
/// a window of 2720 x 1600.
const CELL: (u16, u16) = (4, 8);

/// Paints `ticks` ticks of `scenario`, timing compose + diff for each frame.
fn measure_at(ticks: u32, scenario: Scenario) -> Vec<Sample> {
    // As the app's composer is: the ice of the start-up frames grows in.
    let mut composer = Composer::new().creeping();
    composer.set_snow(scenario.snow);
    let mut prev: Option<Frame> = None;
    let mut out = Vec::new();
    let mut samples = Vec::new();
    let mut pictures = Layer::default();
    let per_period = scenario.schedule.frames_per_period();
    each_input(ticks, scenario, |i, input| {
        out.clear();
        // The app draws the frame between ticks as a snow frame when the snow has one.
        let mut copy = prev
            .clone()
            .filter(|_| i % per_period != 0 && scenario.snow.is_fast());
        let start = Instant::now();
        let fast = copy.as_mut().and_then(|f| {
            let cells = composer.snow_frame(input.t_ms, f)?;
            diff_cells(prev.as_ref()?, f, &cells, CAPS, &mut out)
        });
        let (frame, cells) = if let (Some(cells), Some(frame)) = (fast, copy) {
            (frame, cells)
        } else {
            out.clear();
            let frame = composer.compose(input, scenario.cols, scenario.rows);
            let cells = diff(prev.as_ref(), &frame, CAPS, &mut out);
            // As the app does with each frame it composes whole.
            pictures.set(composer.sprites(CELL));
            (frame, cells)
        };
        pictures.append(prev.is_none(), Some(CELL), &mut out);
        let us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
        samples.push((us, cells as u64, out.len() as u64));
        prev = Some(frame);
    });
    samples
}

/// Microseconds `f` takes.
fn time_us(f: impl FnOnce()) -> u64 {
    let start = Instant::now();
    f();
    u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX)
}

/// The start-up and the recorded samples of `all`.
fn split_startup(all: &[Sample], schedule: Schedule) -> (&[Sample], &[Sample]) {
    all.split_at((STARTUP_FRAMES * schedule.frames_per_period()) as usize)
}

/// A count of samples as the report holds it.
fn count(samples: &[Sample]) -> u32 {
    u32::try_from(samples.len()).unwrap_or(u32::MAX)
}

/// [`run_bench_at`] at 5 frames a second.
pub fn run_bench(frames: u32, out: &mut dyn Write) -> io::Result<BenchReport> {
    let schedule = Schedule::Fps5;
    run_bench_at(Plan { frames, schedule }, out)
}

/// Runs the benchmark as planned and writes the report to `out`: a line for the recorded
/// frames after `STARTUP_FRAMES` start-up ticks, a line for the start-up frames, the two lines
/// of the full fleet, a line for each window size of [`sizes::SIZES`], then the cost of each
/// of those fleets and sizes per period and per second.
pub fn run_bench_at(plan: Plan, out: &mut dyn Write) -> io::Result<BenchReport> {
    report(plan, true, out)
}

/// [`run_bench`] without the window sizes, which take most of its time, for the tests that read
/// only the lines written before theirs.
#[cfg(test)]
fn run_bench_unsized(frames: u32, out: &mut dyn Write) -> io::Result<BenchReport> {
    let schedule = Schedule::Fps5;
    report(Plan { frames, schedule }, false, out)
}

/// [`run_bench_at`], measuring the window sizes only if `every_size`.
fn report(plan: Plan, every_size: bool, out: &mut dyn Write) -> io::Result<BenchReport> {
    let Plan { frames, schedule } = plan;
    let ticks = STARTUP_FRAMES + frames;
    let all = measure_at(ticks, Scenario::of(Profile::Basic, COLS, ROWS, schedule));
    let (startup, samples) = split_startup(&all, schedule);
    let series = |of: &[Sample], pick: fn(&Sample) -> u64| {
        stats(&mut of.iter().map(pick).collect::<Vec<_>>())
    };
    let big = big_json_line();
    let json_big_us = time_us(|| drop(ccworld_json::parse(&big)));
    let small = small_json_lines();
    let json_small_us = time_us(|| small.iter().for_each(|l| drop(ccworld_json::parse(l))));
    let mut report = BenchReport {
        frames: count(samples),
        frame_us: series(samples, |s| s.0),
        changed_cells: series(samples, |s| s.1),
        bytes: series(samples, |s| s.2),
        json_big_us,
        json_small_us,
        startup_frame_us: series(startup, |s| s.0),
        startup_cells: series(startup, |s| s.1),
        startup_bytes: series(startup, |s| s.2),
        figures: Vec::new(),
    };
    writeln!(
        out,
        "frames {} · frame µs {}/{} · changed cells {}/{} · bytes {}/{}/{} · json 4MiB µs {} · json 10k µs {}",
        report.frames,
        report.frame_us.mean,
        report.frame_us.p99,
        report.changed_cells.mean,
        report.changed_cells.p95,
        report.bytes.mean,
        report.bytes.p95,
        report.bytes.max,
        report.json_big_us,
        report.json_small_us,
    )?;
    writeln!(
        out,
        "start-up frames {}, not in the line above · frame µs {}/{} · changed cells {}/{} · bytes {}/{}",
        startup.len(),
        report.startup_frame_us.mean,
        report.startup_frame_us.max,
        report.startup_cells.mean,
        report.startup_cells.max,
        report.startup_bytes.mean,
        report.startup_bytes.max,
    )?;
    let window = u64::from(COLS) * u64::from(ROWS);
    let basic = Cost::of(schedule, samples);
    report.figures = basic_figures(&report, &basic, count(startup));
    let (figures, full) = write_full(plan, out)?;
    report.figures.extend(figures);
    let sizes = if every_size {
        sizes::measure_sizes(frames, schedule)
    } else {
        Vec::new()
    };
    sizes::write_sizes(&sizes, out)?;
    report
        .figures
        .extend(sizes.iter().flat_map(sizes::SizeReport::figures));
    basic.write("basic 272x80", window, out)?;
    full.write("full 272x80", window, out)?;
    for size in &sizes {
        size.write_cost(out)?;
    }
    Ok(report)
}

/// The frames and JSON timings as a bench section.
fn frame_section(plan: Plan, out: &mut dyn Write) -> io::Result<Vec<Figure>> {
    run_bench_at(plan, out).map(|report| report.figures)
}

/// How many frames a line counts, as a figure.
fn frame_count(scenario: &str, frames: u32) -> Figure {
    Figure::recorded("frames", scenario, u64::from(frames), Unit::Count)
}

/// The figures of the basic fleet: its cost on the schedule, the JSON timings and the
/// start-up frames.
fn basic_figures(r: &BenchReport, cost: &Cost, startup_frames: u32) -> Vec<Figure> {
    let (steady, startup) = ("basic 272x80", "basic 272x80 start-up");
    let mut figures = vec![frame_count(steady, r.frames)];
    figures.extend(cost.figures(steady, u64::from(COLS) * u64::from(ROWS)));
    snow::judge(Snow::Normal, &mut figures);
    figures.push(Figure::judged(
        &budget::JSON_LINE,
        "json 4MiB",
        r.json_big_us,
    ));
    figures.push(Figure::judged(
        &budget::JSON_LINES,
        "json 10k lines",
        r.json_small_us,
    ));
    figures.push(frame_count(startup, startup_frames));
    figures.extend(figure::startup(
        startup,
        r.startup_frame_us,
        r.startup_cells,
        r.startup_bytes,
    ));
    figures
}

/// Writes the two frame lines of the `full` profile, each starting with `full`, and returns
/// its figures and its cost on the schedule.
fn write_full(plan: Plan, out: &mut dyn Write) -> io::Result<(Vec<Figure>, Cost)> {
    let Plan { frames, schedule } = plan;
    let full = Scenario::of(Profile::Full, COLS, ROWS, schedule);
    let all = measure_at(STARTUP_FRAMES + frames, full);
    let (startup, samples) = split_startup(&all, schedule);
    let series = |of: &[Sample], pick: fn(&Sample) -> u64| {
        stats(&mut of.iter().map(pick).collect::<Vec<_>>())
    };
    let (us, cells, bytes) = (
        series(samples, |s| s.0),
        series(samples, |s| s.1),
        series(samples, |s| s.2),
    );
    writeln!(
        out,
        "full · frames {} · frame µs {}/{} · changed cells {}/{} · bytes {}/{}/{}",
        samples.len(),
        us.mean,
        us.p99,
        cells.mean,
        cells.p95,
        bytes.mean,
        bytes.p95,
        bytes.max,
    )?;
    let mut figures = vec![frame_count("full 272x80", count(samples))];
    let window = u64::from(COLS) * u64::from(ROWS);
    let cost = Cost::of(schedule, samples);
    figures.extend(cost.figures("full 272x80", window));
    snow::judge(Snow::Normal, &mut figures);
    let (us, cells, bytes) = (
        series(startup, |s| s.0),
        series(startup, |s| s.1),
        series(startup, |s| s.2),
    );
    writeln!(
        out,
        "full · start-up frames {} · frame µs {}/{} · changed cells {}/{} · bytes {}/{}",
        startup.len(),
        us.mean,
        us.max,
        cells.mean,
        cells.max,
        bytes.mean,
        bytes.max,
    )?;
    figures.push(frame_count("full 272x80 start-up", count(startup)));
    figures.extend(figure::startup("full 272x80 start-up", us, cells, bytes));
    Ok((figures, cost))
}
