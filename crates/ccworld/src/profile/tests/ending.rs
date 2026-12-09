//! Tests for how a run ends: quit, a sampler that panics, a sampler too slow to wait for, and
//! one that is slow but worth waiting for. The sampler is made to misbehave through the debug
//! log's busy-time closure, which it calls on every sample and at the end.

use super::*;
use ccworld_json::Value;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

fn text<'a>(line: &'a Value, name: &str) -> Option<&'a str> {
    line.get(name).and_then(Value::as_str)
}

fn last_is_final(path: &Path) -> bool {
    let all = lines(path);
    let last = all.last().unwrap();
    kind(last) == "summary" && last.get("final").and_then(Value::as_bool) == Some(true)
}

fn wait_for_final(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !last_is_final(path) {
        assert!(Instant::now() < deadline, "no final summary came");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_run_stopped_by_the_app_ends_with_a_summary_that_says_it_quit() {
    let dir = TempDir::new("profile-quit");
    let guard = start(Some(settings(&dir))).unwrap().unwrap();
    let path = guard.path().to_path_buf();
    drop(guard);
    let all = lines(&path);
    assert_eq!(text(all.last().unwrap(), "ended"), Some("quit"));
}

#[test]
fn a_sampler_that_panics_still_leaves_a_final_summary_saying_so() {
    let dir = TempDir::new("profile-panic");
    let mut settings = settings(&dir);
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&calls);
    // Every call panics, the one the last summary would make as well: that summary has to be
    // written without asking the closure.
    settings.log_busy_ns = Some(Box::new(move || {
        seen.fetch_add(1, Ordering::SeqCst);
        panic!("the log's clock broke");
    }));
    let guard = start(Some(settings)).unwrap().unwrap();
    let path = guard.path().to_path_buf();
    wait_for_final(&path);
    let started = Instant::now();
    drop(guard);
    assert!(started.elapsed() < Duration::from_secs(2));
    let all = lines(&path);
    let last = all.last().unwrap();
    assert_eq!(text(last, "ended"), Some("panic"));
    assert_eq!(kind(last), "summary");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_sampler_that_does_not_answer_is_left_behind_after_the_wait_and_still_finishes_late() {
    let dir = TempDir::new("profile-stuck");
    let mut settings = settings(&dir);
    settings.join_wait = Duration::from_millis(150);
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    settings.log_busy_ns = Some(Box::new(move || {
        // Blocks until the test lets go, then every later call finds the gate open.
        gate.lock().unwrap().recv().ok();
        0
    }));
    let guard = start(Some(settings)).unwrap().unwrap();
    let path = guard.path().to_path_buf();
    thread::sleep(Duration::from_millis(60));
    let started = Instant::now();
    drop(guard);
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(150), "{waited:?}");
    assert!(waited < Duration::from_secs(2), "{waited:?}");
    assert!(!last_is_final(&path));
    drop(release);
    wait_for_final(&path);
}

#[test]
fn a_sampler_that_is_slow_to_finish_is_waited_for_within_the_limit() {
    let dir = TempDir::new("profile-slow");
    let mut settings = settings(&dir);
    settings.join_wait = Duration::from_secs(20);
    settings.log_busy_ns = Some(Box::new(|| {
        thread::sleep(Duration::from_millis(120));
        0
    }));
    let guard = start(Some(settings)).unwrap().unwrap();
    let path = guard.path().to_path_buf();
    drop(guard);
    assert!(last_is_final(&path));
}
