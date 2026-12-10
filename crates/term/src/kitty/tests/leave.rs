//! Tests for what the exit does with input still on its way. None of them depends on a
//! thread being scheduled within a deadline: the ordering test uses a full channel, and the
//! timing tests use limits far apart from each other and from what a loaded machine adds.

use crate::kitty::{Incoming, Kitty, Parts, read_out};
use crate::tty::Runner;
use std::io;
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// A `stty` that, when asked to restore, logs whether the input channel had room: it does
/// only if the exit took the message queued there first.
struct Watching {
    tx: SyncSender<Incoming>,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl Runner for Watching {
    fn run(&self, args: &[&str]) -> io::Result<String> {
        if args == ["-g"] {
            return Ok("saved\n".to_string());
        }
        if args == ["saved"] {
            let line = match self
                .tx
                .try_send(Incoming::Bytes(Vec::new(), Instant::now()))
            {
                Ok(()) => "read out first",
                Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => "restored first",
            };
            self.log.lock().unwrap().push(line);
        }
        Ok(String::new())
    }
}

#[test]
fn input_queued_at_exit_is_read_out_before_the_settings_are_restored() {
    let (tx, incoming) = mpsc::sync_channel(1);
    let report = tx.clone();
    let log = Arc::default();
    let parts = Parts {
        out: Box::new(io::sink()),
        incoming,
        runner: Box::new(Watching {
            tx,
            log: Arc::clone(&log),
        }),
        probe_timeout: Duration::ZERO,
        signalled: Arc::default(),
    };
    let kitty = Kitty::start(parts).unwrap();
    // A focus report that arrived as the person quit.
    report
        .send(Incoming::Bytes(b"\x1b[O".to_vec(), Instant::now()))
        .unwrap();
    drop(kitty);
    assert_eq!(*log.lock().unwrap(), ["read out first"]);
}

#[test]
fn a_held_key_cannot_keep_the_exit_waiting_past_the_wait_limit() {
    // The sender blocks until its message is taken, so input never goes quiet.
    let (tx, incoming) = mpsc::sync_channel(1);
    let sender = thread::spawn(move || {
        while tx
            .send(Incoming::Bytes(b"k".to_vec(), Instant::now()))
            .is_ok()
        {}
    });
    let begun = Instant::now();
    read_out(
        &incoming,
        Duration::from_millis(500),
        Duration::from_millis(100),
    );
    let took = begun.elapsed();
    drop(incoming);
    sender.join().unwrap();
    assert!(took >= Duration::from_millis(100), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

#[test]
fn quiet_input_ends_the_wait_after_the_quiet_window() {
    let (_tx, incoming) = mpsc::channel::<Incoming>();
    let begun = Instant::now();
    read_out(
        &incoming,
        Duration::from_millis(30),
        Duration::from_secs(30),
    );
    let took = begun.elapsed();
    assert!(took >= Duration::from_millis(30), "{took:?}");
    assert!(took < Duration::from_secs(10), "{took:?}");
}
