//! The live bench: runs the real `App` and `Sources` for a number of seconds over a synthetic
//! state directory, painting into a terminal that only counts bytes, and reports what that cost.
//!
//! Must not know: terminal bytes beyond their count, the real home directory or a real terminal.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ccworld_term::diff::diff;
use ccworld_term::{Caps, Frame, Input, Notification, Terminal};

use super::figure::{Figure, Unit};
use super::gauge::{Footprint, Gauge, Held, Used};
use super::{COLS, ROWS, Stats, budget, jobs, stats};
use crate::app::marks::{Marks, Times};
use crate::app::run::{TICK_MS, run};
use crate::app::slow::Slow;
use crate::app::sources::{Probe, Sources};
use crate::app::state::{App, AppParts};
use crate::clock::now_ms;
use crate::model::fleet::Fleet;
use crate::model::notify::Notifier;
use crate::names_file::NamesFile;
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::procs::probe_starts;
use crate::profile::{Counters, Reader};
use crate::tokens::worker::Worker;

mod chores;
mod state;

use chores::{Chores, micros};
use state::Busy;
#[cfg(test)]
use state::{FIRST_PID, LINE_BYTES, transcript_text};
pub use state::{build_state, paths_of, write_session};

/// The longest run: the terminal keeps one count and one instant per frame, so a cap on the
/// seconds is a cap on its memory (18,000 frames, under 0.5 MB) and the report needs no sampling.
pub const MAX_SECS: u32 = 3600;
/// A gap between two frames longer than this many ticks counts as a late tick.
const LATE_TICKS: u64 = 2;

/// A terminal that diffs every frame into a counter and shows nothing. It reports a fine size
/// and text scaling, and answers every focus check with "no window is focused".
pub struct NullTerminal {
    /// Columns and rows reported.
    size: (u16, u16),
    /// Bytes the diffs would have written.
    bytes: u64,
    /// Notifications sent.
    notices: u64,
    /// Frames presented.
    frames: u64,
    /// The frame shown last, which the next diff starts from.
    prev: Option<Frame>,
    /// Bytes written per frame.
    per_frame: Vec<u64>,
    /// When each frame was presented.
    at: Vec<Instant>,
    /// When the terminal was made.
    born: Instant,
    /// Milliseconds from `born` to the first frame.
    first_ms: Option<u64>,
    /// True while a focus check waits for its answer.
    asked: bool,
    /// What the bench does while the app waits.
    chores: Option<Chores>,
}

impl NullTerminal {
    /// A terminal of `cols` by `rows` cells that has shown nothing yet.
    pub fn new(cols: u16, rows: u16) -> NullTerminal {
        NullTerminal {
            size: (cols, rows),
            bytes: 0,
            notices: 0,
            frames: 0,
            prev: None,
            per_frame: Vec::new(),
            at: Vec::new(),
            born: Instant::now(),
            first_ms: None,
            asked: false,
            chores: None,
        }
    }

    /// Total bytes the frames presented so far would have written.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// How many notifications were sent.
    pub fn notices(&self) -> u64 {
        self.notices
    }

    /// How many frames were presented.
    pub fn frames(&self) -> u64 {
        self.frames
    }
}

impl Terminal for NullTerminal {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn caps(&self) -> Caps {
        Caps { text_scale: true }
    }

    /// Answers a pending focus check at once; otherwise sleeps the whole `timeout`, as a
    /// terminal with nothing to say would.
    fn poll_input(&mut self, timeout: Duration) -> Vec<Input> {
        if std::mem::take(&mut self.asked) {
            return vec![Input::Focused { pids: Vec::new() }];
        }
        let from = Instant::now();
        if let Some(chores) = self.chores.as_mut().filter(|_| !timeout.is_zero()) {
            chores.work(from);
        }
        std::thread::sleep(timeout.saturating_sub(from.elapsed()));
        Vec::new()
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        let mut out = Vec::new();
        diff(self.prev.as_ref(), frame, self.caps(), &mut out);
        let written = out.len() as u64;
        self.bytes += written;
        self.frames += 1;
        self.per_frame.push(written);
        self.at.push(Instant::now());
        if self.first_ms.is_none() {
            self.first_ms = Some(u64::try_from(self.born.elapsed().as_millis()).unwrap_or(0));
        }
        self.prev = Some(frame.clone());
        Ok(())
    }

    fn notify(&mut self, _n: &Notification) -> io::Result<()> {
        self.notices += 1;
        Ok(())
    }

    fn focus_session(&mut self, _pid: u32) {}

    fn request_focused(&mut self, _pids: &[u32]) {
        self.asked = true;
    }

    fn remote_status(&self) -> Option<String> {
        None
    }

    fn signalled(&self) -> Option<i32> {
        None
    }
}

/// What a live run is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveSpec {
    /// Seconds to run, in the real clock.
    pub secs: u32,
    /// Synthetic sessions.
    pub sessions: u32,
    /// Size of each session's transcript, in bytes.
    pub transcript_bytes: u64,
    /// Whether every session gets one more line and one more event each second.
    pub busy: bool,
    /// The window painted, in columns and rows.
    pub size: (u16, u16),
}

/// What a command line may choose about a live run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveShape {
    /// Synthetic sessions.
    pub sessions: u32,
    /// Whether they keep working.
    pub busy: bool,
    /// The one window size to run at, with nothing else measured.
    pub size: Option<(u16, u16)>,
}

impl Default for LiveShape {
    fn default() -> LiveShape {
        let spec = LiveSpec::default();
        LiveShape {
            sessions: spec.sessions,
            busy: spec.busy,
            size: None,
        }
    }
}

/// What the live bench asks the machine; the default asks nothing.
#[derive(Clone, Debug, Default)]
pub struct Host {
    /// Reads the process's CPU time and resident memory.
    pub reader: Option<Reader>,
    /// Reads the process's memory footprint.
    pub footprint: Option<Footprint>,
    /// Whether `/proc` answers which processes are alive.
    pub proc_exists: bool,
    /// The `ps` that answers it elsewhere.
    pub ps: Option<PathBuf>,
    /// The `date` the token worker asks for the local day.
    pub date: Option<PathBuf>,
}

impl Default for LiveSpec {
    /// 20 sessions of 2 MiB each for a minute, the case the first-frame budget is set for.
    fn default() -> LiveSpec {
        LiveSpec {
            secs: 60,
            sessions: 20,
            transcript_bytes: 2 << 20,
            busy: false,
            size: (COLS, ROWS),
        }
    }
}

/// What one live run measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveReport {
    /// Milliseconds from the start of the run to the first frame presented.
    pub first_frame_ms: u64,
    /// Frames presented.
    pub frames: u64,
    /// Bytes written per frame.
    pub bytes: Stats,
    /// Frames that came more than two ticks after the one before.
    pub ticks_late: u64,
    /// Bytes per second of the run.
    pub second_bytes: PerSecond,
    /// What each tick and each of its jobs took.
    pub times: Times,
    /// What the process used.
    pub used: Used,
    /// A figure for every number the report's line prints.
    pub figures: Vec<Figure>,
}

/// Bytes a second, over a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PerSecond {
    /// All the bytes over the time the frames cover.
    pub mean: u64,
    /// The bytes of the second that had the most.
    pub worst: u64,
}

/// The bytes per second of frames presented `at_ms` after the first, in rising order, that
/// wrote `bytes`. The last frame covers one tick.
fn per_second(at_ms: &[u64], bytes: &[u64]) -> PerSecond {
    let covered_ms = at_ms.last().map_or(TICK_MS, |&last| last + TICK_MS);
    let frames: Vec<(u64, u64)> = at_ms.iter().copied().zip(bytes.iter().copied()).collect();
    let worst = frames
        .chunk_by(|a, b| a.0 / 1000 == b.0 / 1000)
        .map(|second| second.iter().map(|f| f.1).sum())
        .max();
    PerSecond {
        mean: bytes.iter().sum::<u64>() * 1000 / covered_ms,
        worst: worst.unwrap_or(0),
    }
}

/// The second a session started at `started_ms` is reported to have, as the probe answers it.
fn start_second(started_ms: u64) -> u64 {
    started_ms / 1000
}

/// Ticks in `secs` seconds.
fn ticks_for(secs: u32) -> u64 {
    u64::from(secs) * 1000 / TICK_MS
}

/// How many of `gaps_ms`, the times between frames, are longer than [`LATE_TICKS`] ticks.
fn late_ticks(gaps_ms: &[u64]) -> u64 {
    gaps_ms
        .iter()
        .filter(|&&g| g > LATE_TICKS * TICK_MS)
        .count() as u64
}

/// The app a live run drives, over the synthetic home at `paths`, started at `started` ms.
pub fn app_of(paths: &Paths, started: u64) -> App {
    let names = NamesFile::load(paths.names_file());
    App::new(AppParts {
        fleet: Fleet::new(names.all(), started),
        names,
        notifier: Notifier::new(started),
        started_ms: started,
        date: Box::new(|_| None),
        prefs: PrefsFile::load(paths.prefs_file()),
        uid: 0,
        home: String::new(),
    })
}

/// The liveness probe of a live run: every synthetic pid is alive and started in `start_s`.
/// The system is asked all the same, for what asking costs and as often as it is asked on this
/// machine. Where asking starts a `ps`, the time it took is added to `children_us`: its CPU
/// time is not the process's, and cannot be more than that time.
fn probe_of(
    proc_exists: bool,
    ps: Option<PathBuf>,
    start_s: u64,
    children_us: Arc<AtomicU64>,
) -> Probe {
    Box::new(move |pids, now_s| {
        let from = Instant::now();
        drop(probe_starts(pids, now_s, proc_exists, ps.as_deref()));
        if !proc_exists {
            children_us.fetch_add(micros(from.elapsed()), Ordering::Relaxed);
        }
        Some(pids.iter().map(|&p| (p, start_s)).collect())
    })
}

/// Runs the real app for `spec.secs` seconds on the real clock over the state `build_state`
/// writes under `root` (which must not be a real home), and writes one report line to `out`.
/// With `profile` the frame loop records each frame there, for a profiler the caller runs.
/// Fails with `InvalidInput` for more than [`MAX_SECS`] seconds.
pub fn run_live(
    root: &Path,
    spec: &LiveSpec,
    host: Host,
    profile: Option<Arc<Counters>>,
    out: &mut dyn Write,
) -> io::Result<LiveReport> {
    if spec.secs > MAX_SECS {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let started = now_ms();
    build_state(root, spec, started)?;
    let paths = paths_of(root);
    let uid = fs::metadata(root)?.uid();
    // The token worker, as the real run has: its memory and CPU are the process's too.
    let worker = Worker::new(paths.clone(), uid, host.date);
    let app = app_of(&paths, started).with_tokens(worker.start());
    let mut app = match profile {
        Some(counters) => app.with_profile(counters),
        None => app,
    };
    let proc_exists = host.proc_exists;
    let children_us = Arc::new(AtomicU64::new(0));
    let probe = probe_of(
        proc_exists,
        host.ps,
        start_second(started),
        Arc::clone(&children_us),
    );
    let mut sources = Sources::new(paths.clone(), probe, proc_exists, Slow::new(paths, uid));
    let born = Instant::now();
    let marks = Marks::new(Box::new(move || micros(born.elapsed())));
    app.mark_jobs(marks.clone());
    sources.mark_jobs(marks.clone());
    let busy = spec.busy.then(|| Busy::new(root, spec));
    let mut term = NullTerminal::new(spec.size.0, spec.size.1);
    term.chores = Some(Chores::new(Gauge::start(host.reader, host.footprint), busy));
    let from = Instant::now();
    let ticks = ticks_for(spec.secs);
    run(&mut app, &mut sources, &mut term, &now_ms, Some(ticks))?;
    let wall_us = micros(from.elapsed());
    let used = match term.chores.take() {
        Some(chores) => chores.finish(wall_us, children_us.load(Ordering::Relaxed))?,
        None => Used::default(),
    };

    let gaps: Vec<u64> = term
        .at
        .windows(2)
        .map(|w| u64::try_from(w[1].duration_since(w[0]).as_millis()).unwrap_or(u64::MAX))
        .collect();
    let ticks_late = late_ticks(&gaps);
    let at_ms: Vec<u64> = term
        .at
        .iter()
        .map(|at| u64::try_from(at.duration_since(term.at[0]).as_millis()).unwrap_or(u64::MAX))
        .collect();
    // Before `stats`, which sorts the bytes out of the order of their instants.
    let second_bytes = per_second(&at_ms, &term.per_frame);
    let mut report = LiveReport {
        first_frame_ms: term.first_ms.unwrap_or(0),
        frames: term.frames,
        bytes: stats(&mut term.per_frame),
        ticks_late,
        second_bytes,
        times: marks.times(),
        used,
        figures: Vec::new(),
    };
    report.figures = live_figures(&report, spec);
    writeln!(
        out,
        "live: first frame ms {} · frames {} · bytes {}/{}/{}/{} · late ticks {} · bytes per second {}/{}",
        report.first_frame_ms,
        report.frames,
        report.bytes.mean,
        report.bytes.p95,
        report.bytes.p99,
        report.bytes.max,
        report.ticks_late,
        report.second_bytes.mean,
        report.second_bytes.worst,
    )?;
    Ok(report)
}

/// What reports call a run of `spec`: the size is named when it is not the usual one.
pub fn scenario_of(spec: &LiveSpec) -> String {
    let busy = if spec.busy { " busy" } else { "" };
    let (cols, rows) = spec.size;
    let size = if spec.size == LiveSpec::default().size {
        String::new()
    } else {
        format!(" {cols}x{rows}")
    };
    format!("live {} sessions{busy}{size}", spec.sessions)
}

/// The figures of the numbers the line of a run of `spec` prints.
fn live_figures(r: &LiveReport, spec: &LiveSpec) -> Vec<Figure> {
    let scenario = scenario_of(spec);
    let recorded = |key, value, unit| Figure::recorded(key, &scenario, value, unit);
    vec![
        Figure::judged(&budget::FIRST_FRAME, &scenario, r.first_frame_ms),
        recorded("frames", r.frames, Unit::Count),
        Figure::judged(&budget::BYTES_PER_FRAME, &scenario, r.bytes.mean),
        recorded("bytes_p95", r.bytes.p95, Unit::Bytes),
        recorded("bytes_p99", r.bytes.p99, Unit::Bytes),
        recorded("bytes_max", r.bytes.max, Unit::Bytes),
        recorded("late_ticks", r.ticks_late, Unit::Count),
        recorded("bytes_per_second", r.second_bytes.mean, Unit::Bytes),
        recorded("bytes_worst_second", r.second_bytes.worst, Unit::Bytes),
    ]
}

/// Writes what a run's one line leaves out (the job table, the whole tick, the CPU share and
/// the memory) and returns the figures of those.
pub fn write_details(
    r: &LiveReport,
    spec: &LiveSpec,
    out: &mut dyn Write,
) -> io::Result<Vec<Figure>> {
    let scenario = scenario_of(spec);
    jobs::write(&r.times, out)?;
    let mut figures = jobs::figures(&r.times, &scenario);
    let used = r.used;
    if let Some(share) = used.cpu_x100 {
        writeln!(out, "cpu: {}.{:02}% of a core", share / 100, share % 100)?;
        figures.push(Figure::judged(&budget::CPU_MEAN, &scenario, share));
    }
    if let Some((end, max)) = used.rss_end.zip(used.rss_max) {
        writeln!(out, "resident memory: end {end} B · largest {max} B")?;
        for (key, bytes) in [("rss_end", end), ("rss_max", max)] {
            figures.push(Figure::recorded(key, &scenario, bytes, Unit::Bytes));
        }
    }
    if let Some(Held {
        mean,
        median,
        p99,
        samples,
    }) = used.footprint
    {
        writeln!(
            out,
            "memory footprint: mean {mean} B · median {median} B · p99 {p99} B · {samples} samples"
        )?;
        for (budget, bytes) in [
            (budget::FOOTPRINT_MEAN, mean),
            (budget::FOOTPRINT_MEDIAN, median),
            (budget::FOOTPRINT_P99, p99),
        ] {
            figures.push(Figure::judged(&budget, &scenario, bytes));
        }
    }
    Ok(figures)
}

#[cfg(test)]
mod tests;
