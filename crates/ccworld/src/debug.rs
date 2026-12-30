//! The debug log (docs/decisions/0051): one JSON object per line in size-capped, rotating files
//! in ccworld's state directory, written by a thread of its own. It is off unless asked for, and
//! then it costs a single atomic read per event when the event's level is not wanted.
//!
//! Must not know: what the app does. Callers hand over names and numbers, shortened with
//! `redact` when they come from a person or a model.

#[cfg(test)]
pub(crate) mod capture;
mod files;
mod inspect;
mod line;
mod logger;
mod panic;
pub mod redact;

use std::io;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

pub use inspect::{path_report, tail};
pub use line::Value;
pub use logger::{KEEP_FILES, Logger, MAX_FILE_BYTES, QUEUE_LINES, Settings};
pub use panic::install_panic_hook;

/// How noisy an event is. A log written at one level holds the events at that level and the
/// quieter ones above it in this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Something broke.
    Error = 1,
    /// Something is wrong but ccworld carried on.
    Warn,
    /// A decision or a change worth knowing about; the default.
    Info,
    /// More detail about decisions.
    Debug,
    /// Every key and every poll.
    Trace,
}

impl Level {
    /// The name written in a line.
    pub fn name(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Info => "info",
            Level::Debug => "debug",
            Level::Trace => "trace",
        }
    }
}

/// The level asked for by the `--debug` flag and the value of `CCWORLD_DEBUG`, or `None` when
/// neither asks for a log: `trace` gives trace, `1` or the flag gives info, anything else
/// (`0` and empty included) gives nothing.
pub fn level_from(flag: bool, variable: Option<&str>) -> Option<Level> {
    match variable.map(str::trim) {
        Some("trace") => Some(Level::Trace),
        Some("1") => Some(Level::Info),
        _ if flag => Some(Level::Info),
        _ => None,
    }
}

/// The highest level number being written, or 0 while no log runs.
static LEVEL: AtomicU8 = AtomicU8::new(0);
/// The log running now, for events from anywhere in the app.
static CURRENT: Mutex<Option<Arc<Logger>>> = Mutex::new(None);

/// Whether a level is wanted by `max`, the highest level number written (0 for none).
fn allows(max: u8, level: Level) -> bool {
    level as u8 <= max
}

/// Whether an event at `level` would be written. One atomic read: when no log runs, nothing is
/// allocated and nothing is locked, so a caller asks this before building an event's fields.
pub fn enabled(level: Level) -> bool {
    allows(LEVEL.load(Ordering::Relaxed), level)
}

/// A named value for an event's fields.
pub fn field(name: &str, value: impl Into<Value>) -> (String, Value) {
    (name.to_string(), value.into())
}

/// Writes an event to the running log. `fields` is called only if the event is wanted, so
/// nothing is built for an event that is not.
pub fn log(level: Level, area: &str, event: &str, fields: impl FnOnce() -> Vec<(String, Value)>) {
    if !enabled(level) {
        return;
    }
    let logger = CURRENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    // Asked after the log is in hand, so a capture's filter is in force for its own log.
    #[cfg(test)]
    if capture::left_out() {
        return;
    }
    if let Some(logger) = logger {
        logger.log(level, area, event, fields());
    }
}

/// A log that is running. Dropping it ends the log: what is queued is written and the thread
/// is joined.
pub struct Guard {
    /// The log.
    logger: Arc<Logger>,
}

/// Starts the log described by `settings` and makes it the one `log` writes to. `None` starts
/// nothing: no file is made and no thread runs.
pub fn start(settings: Option<Settings>) -> io::Result<Option<Guard>> {
    let Some(settings) = settings else {
        return Ok(None);
    };
    let logger = Arc::new(Logger::start(&settings)?);
    *CURRENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&logger));
    LEVEL.store(settings.level as u8, Ordering::Relaxed);
    Ok(Some(Guard { logger }))
}

impl Guard {
    /// The log, for a panic hook that outlives this guard.
    pub fn logger(&self) -> Arc<Logger> {
        Arc::clone(&self.logger)
    }

    /// Writes an event to this log, if its level is wanted.
    pub fn log(&self, level: Level, area: &str, event: &str, fields: Vec<(String, Value)>) {
        self.logger.log(level, area, event, fields);
    }

    /// Writes the `quit` event with its reason, then ends the log.
    pub fn finish(self, reason: &str) {
        let fields = vec![field("reason", reason)];
        self.logger.log_urgent(Level::Info, "app", "quit", fields);
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let mut current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
        if current
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(c, &self.logger))
        {
            *current = None;
            LEVEL.store(0, Ordering::Relaxed);
        }
        drop(current);
        self.logger.shutdown();
    }
}

#[cfg(test)]
mod tests;
