//! Tests for the panic line and the hook that writes it. The hook is process-wide, so the tests
//! that replace it take turns and ignore panics that are not theirs.

use super::*;
use crate::debug::{Settings, files::list};
use crate::testutil::TempDir;
use std::fs;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

static HOOK: Mutex<()> = Mutex::new(());

fn logger(dir: &Path) -> Arc<Logger> {
    let s = Settings::new(dir.to_path_buf(), Level::Info, 9, "/work/ada".to_string());
    Arc::new(Logger::start(&s).unwrap())
}

fn text(dir: &Path) -> String {
    list(dir)
        .iter()
        .map(|p| fs::read_to_string(p).unwrap())
        .collect()
}

#[test]
fn a_panic_line_carries_message_place_and_the_part_of_the_backtrace_that_matters() {
    let dir = TempDir::new("panic-record");
    let log = logger(dir.path());
    let trace = "0: std::backtrace\n1: rust_begin_unwind\n   at x\n2: ccworld::app::tick";
    record(&log, "boom at /work/ada/proj", "src/app.rs:10", trace);
    let line = text(dir.path());
    assert!(line.contains(r#""area":"app","event":"panic""#), "{line}");
    assert!(line.contains(r#""level":"error""#), "{line}");
    assert!(line.contains(r#""message":"boom at ~/proj""#), "{line}");
    assert!(line.contains(r#""place":"src/app.rs:10""#), "{line}");
    assert!(line.contains("ccworld::app::tick"), "{line}");
    assert!(!line.contains("std::backtrace"), "{line}");
    assert!(!line.contains("/work/ada"), "{line}");
    log.shutdown();
}

#[test]
fn a_backtrace_without_the_marker_is_kept_whole_and_long_ones_are_cut() {
    assert_eq!(after_unwind("a\nb"), "a\nb");
    assert_eq!(after_unwind("a rust_begin_unwind b"), " b");
    let dir = TempDir::new("panic-long");
    let log = logger(dir.path());
    record(&log, &"m".repeat(5000), "", &"t".repeat(20_000));
    let line = text(dir.path());
    assert!(
        line.contains(&format!("{}...", "m".repeat(MESSAGE_CHARS))),
        "len {}",
        line.len()
    );
    assert!(!line.contains(&"m".repeat(MESSAGE_CHARS + 1)));
    assert!(line.contains(&format!("{}...", "t".repeat(BACKTRACE_CHARS))));
    assert!(
        line.contains(r#""event":"panic""#),
        "the line cap must not strip it"
    );
    log.shutdown();
}

#[test]
fn a_real_backtrace_makes_it_into_the_line() {
    let dir = TempDir::new("panic-real");
    let log = logger(dir.path());
    record(&log, "m", "p", &Backtrace::force_capture().to_string());
    let line = text(dir.path());
    assert!(line.contains(r#""backtrace":""#), "{line}");
    assert!(!line.contains(r#""backtrace":"""#), "{line}");
    log.shutdown();
}

/// The earlier hook the tests stand in for: notes the panics that carry `marker`.
fn stand_in(marker: &'static str) -> Arc<AtomicBool> {
    let seen = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&seen);
    panic::set_hook(Box::new(move |info| {
        if info.to_string().contains(marker) {
            flag.store(true, Ordering::SeqCst);
        }
    }));
    seen
}

#[test]
fn the_hook_writes_its_line_then_runs_the_hook_that_was_there() {
    let _turn = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = TempDir::new("panic-hook");
    let log = logger(dir.path());
    let seen = stand_in("hook-test-one");
    install_panic_hook(Arc::clone(&log));
    let caught = panic::catch_unwind(AssertUnwindSafe(|| panic!("hook-test-one")));
    drop(panic::take_hook());
    assert!(caught.is_err());
    assert!(seen.load(Ordering::SeqCst));
    // The line is on the disk already: the hook flushed before it returned.
    let line = text(dir.path());
    assert!(line.contains(r#""event":"panic""#), "{line}");
    assert!(line.contains(r#""message":"hook-test-one""#), "{line}");
    assert!(line.contains("panic/tests.rs"), "{line}");
    log.shutdown();
}

#[test]
fn a_panic_after_the_log_ended_is_only_passed_on() {
    let _turn = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = TempDir::new("panic-ended");
    let log = logger(dir.path());
    let seen = stand_in("hook-test-two");
    install_panic_hook(Arc::clone(&log));
    log.shutdown();
    let caught = panic::catch_unwind(AssertUnwindSafe(|| panic!("hook-test-two")));
    drop(panic::take_hook());
    assert!(caught.is_err());
    assert!(seen.load(Ordering::SeqCst));
    assert!(!text(dir.path()).contains("hook-test-two"));
}

#[test]
fn a_panic_on_another_thread_is_written_too() {
    let _turn = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = TempDir::new("panic-thread");
    let log = logger(dir.path());
    let seen = stand_in("hook-test-three");
    install_panic_hook(Arc::clone(&log));
    let joined = thread::spawn(|| panic!("hook-test-three")).join();
    drop(panic::take_hook());
    assert!(joined.is_err());
    assert!(seen.load(Ordering::SeqCst));
    assert!(text(dir.path()).contains("hook-test-three"));
    log.shutdown();
}

#[test]
fn a_panic_message_is_cut_to_two_hundred_characters() {
    let dir = TempDir::new("panic-short");
    let log = logger(dir.path());
    record(&log, &"q".repeat(300), "", "");
    let line = text(dir.path());
    assert!(
        line.contains(&format!("\"{}...\"", "q".repeat(200))),
        "{line}"
    );
    assert!(!line.contains(&"q".repeat(201)));
    log.shutdown();
}
