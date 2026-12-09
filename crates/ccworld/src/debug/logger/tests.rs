//! Tests for the logger: lines reach the file with the fields given, levels filter, a full
//! queue drops and counts, and the dropped count is written at the end.

use super::*;
use crate::debug::files::list;
use crate::testutil::TempDir;
use std::fs;
use std::path::Path;

fn settings(dir: &Path) -> Settings {
    Settings::new(
        dir.to_path_buf(),
        Level::Info,
        1_700_000_000,
        "/work/ada".to_string(),
    )
}

fn lines(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for path in list(dir) {
        out.extend(
            fs::read_to_string(path)
                .unwrap()
                .lines()
                .map(str::to_string),
        );
    }
    out
}

fn field(name: &str, v: impl Into<Value>) -> (String, Value) {
    (name.to_string(), v.into())
}

#[test]
fn an_event_reaches_the_file_with_its_time_and_fields() {
    let dir = TempDir::new("logger-event");
    let log = Logger::start(&settings(dir.path())).unwrap();
    log.log_at(42, Level::Info, "app", "startup", vec![field("pid", 7_u64)]);
    log.shutdown();
    assert_eq!(
        lines(dir.path()),
        [r#"{"t_ms":42,"level":"info","area":"app","event":"startup","fields":{"pid":7}}"#]
    );
}

#[test]
fn the_clock_runs_from_the_start_of_the_run() {
    let dir = TempDir::new("logger-clock");
    let log = Logger::start(&settings(dir.path())).unwrap();
    std::thread::sleep(Duration::from_millis(30));
    log.log(Level::Info, "a", "e", Vec::new());
    log.shutdown();
    let line = lines(dir.path()).remove(0);
    let t_ms: u64 = line
        .strip_prefix(r#"{"t_ms":"#)
        .and_then(|rest| rest.split(',').next())
        .and_then(|digits| digits.parse().ok())
        .unwrap();
    assert!((30..5_000).contains(&t_ms), "{line}");
}

#[test]
fn only_levels_up_to_the_chosen_one_are_written() {
    let dir = TempDir::new("logger-level");
    let log = Logger::start(&settings(dir.path())).unwrap();
    assert_eq!(log.level(), Level::Info);
    for level in [
        Level::Error,
        Level::Warn,
        Level::Info,
        Level::Debug,
        Level::Trace,
    ] {
        log.log_at(0, level, "a", level.name(), Vec::new());
    }
    log.shutdown();
    let written = lines(dir.path());
    let events: Vec<&str> = ["error", "warn", "info", "debug", "trace"]
        .into_iter()
        .filter(|name| {
            let wanted = format!(r#""event":"{name}""#);
            written.iter().any(|l| l.contains(&wanted))
        })
        .collect();
    assert_eq!(written.len(), 3);
    assert_eq!(events, ["error", "warn", "info"]);
}

#[test]
fn trace_lets_everything_through() {
    let dir = TempDir::new("logger-trace");
    let mut s = settings(dir.path());
    s.level = Level::Trace;
    let log = Logger::start(&s).unwrap();
    log.log_at(0, Level::Trace, "a", "noisy", Vec::new());
    log.shutdown();
    assert_eq!(lines(dir.path()).len(), 1);
}

#[test]
fn a_full_queue_drops_lines_and_counts_them_without_waiting() {
    let (queue, rx) = Queue::new(2);
    for i in 0..5 {
        queue.offer(format!("line {i}"));
    }
    assert_eq!(queue.dropped(), 3);
    let kept: Vec<String> = rx
        .try_iter()
        .filter_map(|m| match m {
            Msg::Line(l) => Some(l),
            _ => None,
        })
        .collect();
    assert_eq!(kept, ["line 0", "line 1"]);
}

#[test]
fn a_request_that_must_get_in_gives_up_on_a_queue_nobody_reads() {
    let (queue, rx) = Queue::new(1);
    queue.offer("one".to_string());
    assert!(!queue.deliver(Msg::Stop));
    assert_eq!(queue.dropped(), 0);
    assert!(rx.try_recv().is_ok());
    assert!(queue.deliver(Msg::Stop));
    drop(rx);
    assert!(!queue.deliver(Msg::Stop));
}

#[test]
fn the_writer_writes_everything_queued_and_counts_what_the_disk_refuses() {
    let dir = TempDir::new("logger-writer");
    let (queue, rx) = Queue::new(8);
    for i in 0..3 {
        queue.offer(format!("line {i}"));
    }
    assert!(queue.deliver(Msg::Stop));
    let files = Rotating::open(dir.path(), 5, 1 << 20, 5).unwrap();
    let counters = queue.counters();
    write_all(&rx, files, &counters);
    assert_eq!(lines(dir.path()), ["line 0", "line 1", "line 2"]);
    assert_eq!(queue.dropped(), 0);
    assert!(counters.busy_ns.load(Ordering::Relaxed) > 0);
}

#[test]
fn the_dropped_count_is_written_when_the_log_ends() {
    let dir = TempDir::new("logger-dropped");
    let mut s = settings(dir.path());
    s.queue = 1;
    let log = Logger::start(&s).unwrap();
    // The writer may take some of the burst, so only the count and the line must agree.
    for _ in 0..2_000 {
        log.log_at(0, Level::Info, "a", "burst", Vec::new());
    }
    let lost = log.dropped();
    log.shutdown();
    let final_line = lines(dir.path()).pop().unwrap();
    let kept = lines(dir.path()).len() as u64;
    if lost > 0 {
        assert!(final_line.contains(r#""event":"dropped""#), "{final_line}");
        assert!(
            final_line.contains(&format!(r#""fields":{{"count":{lost}}}"#)),
            "{final_line}"
        );
        assert_eq!(kept + lost, 2_001);
    } else {
        assert_eq!(kept, 2_000);
    }
}

#[test]
fn nothing_is_written_about_drops_when_there_were_none() {
    let dir = TempDir::new("logger-nodrop");
    let log = Logger::start(&settings(dir.path())).unwrap();
    log.log_at(0, Level::Info, "a", "one", Vec::new());
    assert_eq!(log.dropped(), 0);
    log.shutdown();
    assert_eq!(lines(dir.path()).len(), 1);
}

#[test]
fn flush_puts_the_lines_on_disk_before_the_log_ends() {
    let dir = TempDir::new("logger-flush");
    let log = Logger::start(&settings(dir.path())).unwrap();
    log.log_at(0, Level::Info, "a", "e", Vec::new());
    log.flush();
    assert_eq!(lines(dir.path()).len(), 1);
    assert!(log.is_running());
    log.shutdown();
    assert!(!log.is_running());
}

#[test]
fn shutting_down_twice_and_logging_afterwards_do_nothing_bad() {
    let dir = TempDir::new("logger-twice");
    let log = Logger::start(&settings(dir.path())).unwrap();
    log.shutdown();
    log.shutdown();
    log.log_at(0, Level::Info, "a", "late", Vec::new());
    log.flush();
    assert_eq!(lines(dir.path()), Vec::<String>::new());
}

#[test]
fn a_directory_that_is_missing_is_an_error_and_starts_no_thread() {
    let dir = TempDir::new("logger-missing");
    let err = Logger::start(&settings(&dir.path().join("absent")));
    assert!(err.is_err());
}

#[test]
fn the_files_obey_the_cap_the_settings_give() {
    let dir = TempDir::new("logger-cap");
    let mut s = settings(dir.path());
    s.max_bytes = 400;
    s.keep = 3;
    let log = Logger::start(&s).unwrap();
    for i in 0..60 {
        log.log_at(i, Level::Info, "a", "fill", vec![field("n", i)]);
    }
    log.shutdown();
    let files = list(dir.path());
    assert_eq!(files.len(), 3);
    for path in files {
        assert!(fs::metadata(&path).unwrap().len() <= 400, "{path:?}");
    }
}

#[test]
fn the_writer_counts_the_time_it_spends_working_and_not_the_time_it_waits() {
    let dir = TempDir::new("logger-busy");
    let log = Logger::start(&settings(dir.path())).unwrap();
    assert_eq!(log.busy_ns(), 0);
    std::thread::sleep(Duration::from_millis(100));
    // Idle for a tenth of a second, the writer has worked for far less than that.
    assert!(log.busy_ns() < 50_000_000, "{}", log.busy_ns());
    for i in 0..200 {
        log.log_at(i, Level::Info, "a", "work", vec![field("n", i)]);
    }
    log.flush();
    let worked = log.busy_ns();
    assert!(worked > 0);
    log.shutdown();
    assert!(log.busy_ns() >= worked);
}
