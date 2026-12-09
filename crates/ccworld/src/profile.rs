//! The resource profiler (docs/decisions/0053): once a second it writes the process's CPU use
//! and memory, the frame loop's timing and what the person is doing into a run file in
//! ccworld's state directory, with a rolling summary so a killed run still leaves one. It is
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
mod sampler;
mod summary;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub use counters::{Context, Counters, Interval, PHASES};
pub use files::{KEEP_RUNS, MAX_FILE_BYTES, file_name, list};
pub use process::{PS_EVERY_S, Reader, Reading};
pub use sampler::SUMMARY_EVERY_US;

use sampler::{Env, Plan, Sampler};

/// The name of the sampler's thread.
pub const THREAD: &str = "ccworld-profile";
/// Between two samples.
pub const INTERVAL: Duration = Duration::from_secs(1);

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
    /// The debug log's busy nanoseconds, while a log runs.
    pub log_busy_ns: Option<Box<dyn Fn() -> u64 + Send>>,
    /// Between two samples; [`INTERVAL`] outside tests.
    pub interval: Duration,
    /// The most bytes a run file holds; [`MAX_FILE_BYTES`] outside tests.
    pub max_bytes: u64,
}

impl Settings {
    /// Settings with the standard interval and file cap.
    pub fn new(dir: PathBuf, start_s: u64, reader: Reader) -> Settings {
        Settings {
            dir,
            start_s,
            reader,
            log_busy_ns: None,
            interval: INTERVAL,
            max_bytes: MAX_FILE_BYTES,
        }
    }
}

/// A profiler that is running. Dropping it writes the final summary and ends its thread.
pub struct Guard {
    /// What the frame loop adds to.
    counters: Arc<Counters>,
    /// Tells the thread to stop.
    stop: Sender<()>,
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
    let interval = settings.interval;
    let thread = thread::Builder::new()
        .name(THREAD.to_string())
        .spawn(move || sample_until_stopped(sampler, &rx, interval))?;
    Ok(Some(Guard {
        counters,
        stop,
        thread: Some(thread),
        path,
    }))
}

/// Takes a sample every `interval` until `stop` is sent to or dropped, then writes the final
/// summary. Times are counted from the start so a slow sample does not push later ones back.
fn sample_until_stopped(mut sampler: Sampler, stop: &Receiver<()>, interval: Duration) {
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
    sampler.finish();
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
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

#[cfg(test)]
mod tests;
