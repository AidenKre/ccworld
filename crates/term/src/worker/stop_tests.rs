//! Tests for how the worker thread ends: every switch gets its one answer, whether it was in
//! hand when the thread panicked, queued behind that request, or sent while the thread was
//! still unwinding. The thread is held still by a fake process table, so no test sleeps or
//! depends on which thread is faster.

use super::{STOPPED, SWITCH_DEADLINE, Worker, WorkerParts};
use crate::Input;
use crate::kitty::Incoming;
use crate::locate::ProcessInfo;
use crate::testutil::TempDir;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// How long a test waits for something that must happen.
const WAIT: Duration = Duration::from_secs(5);

/// A process table that stops the worker thread where the test wants it: reading an
/// environment says so, waits for a release, then panics; being dropped, which happens
/// after the worker's own `Drop` and before its channel closes, says so and waits again.
struct Stuck {
    /// What the thread is doing, in words.
    events: Mutex<Sender<&'static str>>,
    /// One message lets the thread go on to its next step.
    release: Mutex<Receiver<()>>,
}

impl Stuck {
    fn wait(&self, event: &'static str) {
        self.events.lock().unwrap().send(event).ok();
        self.release.lock().unwrap().recv_timeout(WAIT).ok();
    }
}

impl ProcessInfo for Stuck {
    fn environ(&self, _pid: u32) -> Option<String> {
        self.wait("reading");
        panic!("the fake is told to panic");
    }

    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }
}

impl Drop for Stuck {
    fn drop(&mut self) {
        self.wait("dropping");
    }
}

/// A worker on a `Stuck` table, its answers, what the thread reports and the way to release
/// it.
struct Held {
    worker: Worker,
    answers: Receiver<Incoming>,
    events: Receiver<&'static str>,
    release: Sender<()>,
}

impl Held {
    fn new(dir: &TempDir) -> Held {
        let (reply, answers) = mpsc::channel();
        let (events_tx, events) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let stuck = Stuck {
            events: Mutex::new(events_tx),
            release: Mutex::new(release_rx),
        };
        let worker = Worker::spawn(WorkerParts {
            focus_deadline: WAIT,
            switch_deadline: SWITCH_DEADLINE,
            remote: Err("no socket".to_string()),
            tmpdir: dir.path().to_path_buf(),
            procs: Box::new(stuck),
            own_uid: 0,
            reply,
            now: Box::new(Instant::now),
        });
        Held {
            worker,
            answers,
            events,
            release,
        }
    }

    /// Waits until the thread reports `event`.
    fn reaches(&self, event: &str) {
        assert_eq!(self.events.recv_timeout(WAIT), Ok(event));
    }

    /// Lets the thread go on from where it waits.
    fn go(&self) {
        self.release.send(()).unwrap();
    }

    /// The next answer, which must be a switch's.
    fn switched(&self) -> (u32, Result<(), String>) {
        match self.answers.recv_timeout(WAIT) {
            Ok(Incoming::Reply(Input::Switched { pid, result })) => (pid, result),
            other => panic!("expected an answer to a switch, got {other:?}"),
        }
    }

    /// The thread has ended, and the answers are all in.
    fn nothing_more(&self) {
        assert!(
            self.answers
                .recv_timeout(Duration::from_millis(50))
                .is_err()
        );
    }
}

fn stopped(pid: u32) -> (u32, Result<(), String>) {
    (pid, Err(STOPPED.to_string()))
}

#[test]
fn a_switch_queued_behind_the_request_that_panics_is_answered_stopped() {
    let dir = TempDir::new("stop-queued");
    let held = Held::new(&dir);
    held.worker.ask_focused(&[1]);
    held.reaches("reading");
    held.worker.switch(10);
    held.worker.switch(11);
    held.go();
    assert_eq!(held.switched(), stopped(10));
    assert_eq!(held.switched(), stopped(11));
    held.go();
    held.nothing_more();
}

#[test]
fn the_switch_that_panics_and_those_behind_it_are_answered_in_order() {
    let dir = TempDir::new("stop-in-hand");
    let held = Held::new(&dir);
    held.worker.switch(10);
    held.reaches("reading");
    held.worker.switch(11);
    held.go();
    assert_eq!(held.switched(), stopped(10));
    assert_eq!(held.switched(), stopped(11));
    held.go();
    held.nothing_more();
    assert_eq!(held.worker.status().as_deref(), Some(STOPPED));
}

#[test]
fn a_switch_sent_after_the_thread_said_stopped_but_before_its_channel_closed_is_answered() {
    let dir = TempDir::new("stop-window");
    let held = Held::new(&dir);
    held.worker.ask_focused(&[1]);
    held.reaches("reading");
    held.go();
    // The worker's `Drop` has run, the receiver is still alive.
    held.reaches("dropping");
    assert_eq!(held.worker.status().as_deref(), Some(STOPPED));
    held.worker.switch(10);
    assert_eq!(held.switched(), stopped(10));
    held.go();
    held.worker.switch(11);
    assert_eq!(held.switched(), stopped(11));
    held.nothing_more();
}

#[test]
fn a_focus_check_that_was_queued_when_the_thread_panicked_leaves_the_slot_free() {
    let dir = TempDir::new("stop-focus-slot");
    let held = Held::new(&dir);
    held.worker.switch(10);
    held.reaches("reading");
    held.worker.ask_focused(&[1]);
    assert!(held.worker.in_flight.load(Ordering::SeqCst));
    held.go();
    held.reaches("dropping");
    assert!(!held.worker.in_flight.load(Ordering::SeqCst));
    held.go();
}

#[test]
fn a_hidden_check_is_not_answered_once_the_thread_has_stopped() {
    let dir = TempDir::new("stop-hidden");
    let held = Held::new(&dir);
    held.worker.switch(10);
    held.reaches("reading");
    held.worker.ask_hidden();
    held.go();
    assert_eq!(held.switched(), stopped(10));
    held.reaches("dropping");
    held.worker.ask_hidden();
    held.go();
    held.nothing_more();
}
