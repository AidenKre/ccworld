//! Tests for what the exit does with input still on its way.

use crate::kitty::{Incoming, Kitty, Parts};
use crate::tty::Runner;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// A `stty` that, when asked to restore, waits up to a second for the reader to have
/// handed its last bytes over, and logs whether it had.
struct Watching {
    handed_over: Arc<AtomicBool>,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl Runner for Watching {
    fn run(&self, args: &[&str]) -> io::Result<String> {
        if args == ["-g"] {
            return Ok("saved\n".to_string());
        }
        if args == ["saved"] {
            let end = Instant::now() + Duration::from_secs(1);
            while !self.handed_over.load(Ordering::SeqCst) && Instant::now() < end {
                thread::sleep(Duration::from_millis(1));
            }
            let seen = self.handed_over.load(Ordering::SeqCst);
            let line = if seen {
                "read out first"
            } else {
                "restored first"
            };
            self.log.lock().unwrap().push(line);
        }
        Ok(String::new())
    }
}

#[test]
fn input_queued_at_exit_is_read_out_before_the_settings_are_restored() {
    // A rendezvous channel: the send completes only when the exit takes the message, which
    // stands for a focus report that arrives as the person quits.
    let (tx, incoming) = mpsc::sync_channel(0);
    let (handed_over, log) = (Arc::new(AtomicBool::new(false)), Arc::default());
    let parts = Parts {
        out: Box::new(io::sink()),
        incoming,
        runner: Box::new(Watching {
            handed_over: Arc::clone(&handed_over),
            log: Arc::clone(&log),
        }),
        probe_timeout: Duration::ZERO,
        signalled: Arc::default(),
    };
    let kitty = Kitty::start(parts).unwrap();
    let flag = Arc::clone(&handed_over);
    let sender = thread::spawn(move || {
        let sent = tx.send(Incoming::Bytes(b"\x1b[O".to_vec())).is_ok();
        flag.store(sent, Ordering::SeqCst);
    });
    drop(kitty);
    sender.join().unwrap();
    assert_eq!(*log.lock().unwrap(), ["read out first"]);
}

#[test]
fn a_held_key_cannot_keep_the_exit_waiting_past_the_wait_limit() {
    let (tx, incoming) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let sender = thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) && tx.send(Incoming::Bytes(b"k".to_vec())).is_ok() {
            thread::sleep(Duration::from_millis(5));
        }
    });
    let begun = Instant::now();
    crate::kitty::read_out(&incoming);
    let took = begun.elapsed();
    stop.store(true, Ordering::SeqCst);
    sender.join().unwrap();
    assert!(took >= Duration::from_millis(200), "{took:?}");
    assert!(took < Duration::from_millis(1000), "{took:?}");
}

#[test]
fn quiet_input_lets_the_exit_go_on_at_once() {
    let (_tx, incoming) = mpsc::channel::<Incoming>();
    let begun = Instant::now();
    crate::kitty::read_out(&incoming);
    let took = begun.elapsed();
    assert!(took >= Duration::from_millis(20), "{took:?}");
    assert!(took < Duration::from_millis(150), "{took:?}");
}
