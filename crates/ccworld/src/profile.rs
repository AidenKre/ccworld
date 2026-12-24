//! The resource profiler (docs/decisions/0053): once a second it writes the process's CPU use
//! and memory (with its footprint where the machine can say it, docs/decisions/0117), the frame
//! loop's timing and what the person is doing into a run file in ccworld's state directory, with a rolling summary so a killed run still leaves one. It is
//! off unless asked for, and then it times its own work and the debug log's, so a report can
//! say what ccworld uses with and without them.
//!
//! The frame loop only adds to relaxed atomics ([`Counters`]); a thread of its own takes them
//! each second. Nothing a person wrote can reach a line: lines are built from numbers, flags
//! and words fixed in the program.
//!
//! Must not know: what the app does. Callers hand over numbers.

mod counters;
mod files;
mod hist;
mod line;
mod process;
mod report;
mod sampler;
mod summary;
mod writes;

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub use counters::{Context, Counters, Interval, PHASES};
pub use files::{KEEP_RUNS, MAX_FILE_BYTES, file_name, list};
pub use process::{PS_EVERY_S, Reader, Reading, status_kb};
pub use report::{
    BUCKETS, Doomed, Report, Row, STATES, Select, Verdict, build, doomed, json, remove, text,
};
pub use sampler::SUMMARY_EVERY_US;

use crate::bench::gauge::Footprint;
use sampler::{Env, FootprintSource, Plan, Sampler};

/// The name of the sampler's thread.
pub const THREAD: &str = "ccworld-profile";
/// Samples between two footprint readings that start a process (about 330 an hour, at some
/// 100 million instructions each). Odd, so that thinning, which drops every second old sample,
/// takes every second reading and never all of them.
pub const FOOTPRINT_EVERY: u64 = 11;
/// Between two samples.
pub const INTERVAL: Duration = Duration::from_secs(1);
/// The longest a dropped [`Guard`] waits for the sampler to write its last summary. The app
/// is quitting then, so a sampler stuck in a slow read or write must not hold it up: the
/// thread is left to the end of the process.
pub const JOIN_WAIT: Duration = Duration::from_secs(3);

/// Whether the profiler is asked for: by the flag, or by `CCWORLD_PROFILE` being `1`.
pub fn wanted(flag: bool, variable: Option<&str>) -> bool {
    flag || variable.map(str::trim) == Some("1")
}

/// What a profiler needs to start.
pub struct Settings {
    /// The directory of run files, which must exist and be private.
    pub dir: PathBuf,
    /// When the run began, in seconds since the epoch.
    pub start_s: u64,
    /// Where the process's CPU time and memory come from.
    pub reader: Reader,
    /// Where its footprint comes from; none records none.
    pub footprint: Option<Footprint>,
    /// The debug log's busy nanoseconds, while a log runs.
    pub log_busy_ns: Option<Box<dyn Fn() -> u64 + Send>>,
    /// Between two samples; [`INTERVAL`] outside tests.
    pub interval: Duration,
    /// The most bytes a run file holds; [`MAX_FILE_BYTES`] outside tests.
    pub max_bytes: u64,
    /// The longest a dropped guard waits for the thread; [`JOIN_WAIT`] outside tests.
    pub join_wait: Duration,
}

impl Settings {
    /// Settings with the standard interval and file cap.
    pub fn new(dir: PathBuf, start_s: u64, reader: Reader) -> Settings {
        Settings {
            dir,
            start_s,
            reader,
            footprint: None,
            log_busy_ns: None,
            interval: INTERVAL,
            max_bytes: MAX_FILE_BYTES,
            join_wait: JOIN_WAIT,
        }
    }
}

/// A profiler that is running. Dropping it writes the final summary and ends its thread, and
/// waits for that at most `join_wait`.
pub struct Guard {
    /// What the frame loop adds to.
    counters: Arc<Counters>,
    /// Tells the thread to stop.
    stop: Sender<()>,
    /// Told by the thread when it has written its last line and is about to end.
    done: Receiver<()>,
    /// The longest the drop waits for `done`.
    join_wait: Duration,
    /// The sampler's thread.
    thread: Option<JoinHandle<()>>,
    /// The run file.
    path: PathBuf,
}

/// Starts the profiler described by `settings`. `None` starts nothing: no file or directory is
/// made and no thread runs.
pub fn start(settings: Option<Settings>) -> io::Result<Option<Guard>> {
    let Some(settings) = settings else {
        return Ok(None);
    };
    let counters = Arc::new(Counters::new());
    let origin = Instant::now();
    let reader = settings.reader;
    let env = Env {
        clock: Box::new(move || u64::try_from(origin.elapsed().as_micros()).unwrap_or(u64::MAX)),
        source: reader.name(),
        read_every: reader.every_s(),
        read_spawns: reader.spawns(),
        read: Box::new(move || reader.read()),
        footprint: settings.footprint.map(footprint_source),
        log_busy_ns: settings.log_busy_ns,
    };
    let interval_ms = u64::try_from(settings.interval.as_millis()).unwrap_or(u64::MAX);
    let plan = Plan {
        dir: &settings.dir,
        start_s: settings.start_s,
        interval_ms,
        max_bytes: settings.max_bytes,
        keep: KEEP_RUNS,
    };
    let sampler = Sampler::open(&plan, Arc::clone(&counters), env)?;
    let path = sampler.path().to_path_buf();
    let (stop, rx) = mpsc::channel();
    let (finished, done) = mpsc::channel();
    let interval = settings.interval;
    let thread = thread::Builder::new()
        .name(THREAD.to_string())
        .spawn(move || run_thread(sampler, &rx, interval, &finished))?;
    Ok(Some(Guard {
        counters,
        stop,
        done,
        join_wait: settings.join_wait,
        thread: Some(thread),
        path,
    }))
}

/// How the sampler reads `footprint`: a file every sample, a program less often.
fn footprint_source(footprint: Footprint) -> FootprintSource {
    let spawns = footprint.spawns();
    FootprintSource {
        every: if spawns { FOOTPRINT_EVERY } else { 1 },
        spawns,
        read: Box::new(move || footprint.read()),
    }
}

/// The sampler's thread: samples until stopped and writes the final summary, or, if the
/// sampling panics, writes one saying so and ends. The profiler is not worth a panic of its
/// own that takes the app down, nor a run file with no summary.
fn run_thread(
    mut sampler: Sampler,
    stop: &Receiver<()>,
    interval: Duration,
    finished: &Sender<()>,
) {
    let ran = catch_unwind(AssertUnwindSafe(|| {
        sample_until_stopped(&mut sampler, stop, interval);
    }));
    // A last summary that panics too is lost; there is nothing left to try.
    catch_unwind(AssertUnwindSafe(|| match ran {
        Ok(()) => sampler.finish(),
        Err(_) => sampler.finish_after_panic(),
    }))
    .ok();
    // The guard may have stopped waiting.
    finished.send(()).ok();
}

/// Takes a sample every `interval` until `stop` is sent to or dropped. Times are counted from
/// the start so a slow sample does not push later ones back.
fn sample_until_stopped(sampler: &mut Sampler, stop: &Receiver<()>, interval: Duration) {
    let mut next = Instant::now() + interval;
    loop {
        let wait = next.saturating_duration_since(Instant::now());
        match stop.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => {
                sampler.step();
                next += interval;
                let now = Instant::now();
                if next < now {
                    next = now + interval;
                }
            }
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

impl Guard {
    /// The counters the frame loop adds to.
    pub fn counters(&self) -> Arc<Counters> {
        Arc::clone(&self.counters)
    }

    /// The run file.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // A thread that is already gone has nothing left to stop.
        self.stop.send(()).ok();
        let Some(thread) = self.thread.take() else {
            return;
        };
        // `std` cannot join with a time limit, so the thread says when it is done. A thread
        // that is not done in time is left running: the app is quitting, and a stuck write
        // must not hold the terminal. A closed channel means the thread is gone.
        match self.done.recv_timeout(self.join_wait) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                thread.join().ok();
            }
        }
    }
}

#[cfg(test)]
mod tests;
