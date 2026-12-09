//! The panic hook: a panic writes one `panic` line with its message, place and backtrace, and
//! the log is flushed before the hook that was there runs.
//!
//! Must not know: what panicked.

use std::backtrace::Backtrace;
use std::panic::{self, PanicHookInfo};
use std::sync::Arc;
use std::thread;

use super::logger::{Logger, WRITER_THREAD};
use super::redact::clip;
use super::{Level, field};

/// Most characters of a panic's message.
const MESSAGE_CHARS: usize = 1000;
/// Most characters of a backtrace, apart from the message cap: its first frames are the panic
/// machinery, so the part that matters comes late and needs room of its own.
const BACKTRACE_CHARS: usize = 4000;

/// Makes a panic write its line to `logger` and flush before the hook that is there now runs.
/// A panic on the writer thread is not written (it would wait on itself), and once the log has
/// ended the hook only passes the panic on.
pub fn install_panic_hook(logger: Arc<Logger>) {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let on_writer = thread::current().name() == Some(WRITER_THREAD);
        if logger.is_running() && !on_writer {
            let backtrace = Backtrace::force_capture().to_string();
            record(&logger, &message(info), &place(info), &backtrace);
        }
        previous(info);
    }));
}

/// The text a panic carried.
fn message(info: &PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic with no text".to_string())
}

/// The file and line a panic came from.
fn place(info: &PanicHookInfo<'_>) -> String {
    info.location()
        .map_or_else(String::new, |l| format!("{}:{}", l.file(), l.line()))
}

/// What follows the panic machinery in a backtrace as `Backtrace` prints it, or all of it when
/// that is not found.
fn after_unwind(backtrace: &str) -> &str {
    backtrace
        .split_once("rust_begin_unwind")
        .map_or(backtrace, |(_, rest)| rest)
}

/// Writes the `panic` line and puts it on the disk.
pub fn record(logger: &Logger, message: &str, place: &str, backtrace: &str) {
    logger.log(
        Level::Error,
        "app",
        "panic",
        vec![
            field("message", clip(message, MESSAGE_CHARS)),
            field("place", place),
            field("backtrace", clip(after_unwind(backtrace), BACKTRACE_CHARS)),
        ],
    );
    logger.flush();
}

#[cfg(test)]
mod tests;
