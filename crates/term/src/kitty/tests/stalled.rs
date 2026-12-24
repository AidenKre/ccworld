//! Tests for a terminal that stops reading: writes to it do not return until it reads again.

use std::io::{self, Write};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::{Out, SAVED, Stty, bytes, glyph, parts, scaled_replies};
use crate::diff::diff;
use crate::graphics::{Picture, Sprite};
use crate::kitty::{Incoming, Kitty, Parts};
use crate::notify::notification_bytes;
use crate::{Caps, Frame, Input, Key, Notification, Terminal};

/// Longer than any step here takes, and far shorter than a hang.
pub(super) const LIMIT: Duration = Duration::from_secs(10);
const CAPS: Caps = Caps { text_scale: true };

/// An `Out` whose writes wait while the gate is shut.
#[derive(Clone, Default)]
pub(super) struct Gated {
    pub(super) out: Out,
    shut: Arc<(Mutex<bool>, Condvar)>,
}

impl Gated {
    pub(super) fn shut(&self) {
        *self.shut.0.lock().unwrap() = true;
    }

    pub(super) fn open(&self) {
        *self.shut.0.lock().unwrap() = false;
        self.shut.1.notify_all();
    }

    /// The bytes taken once there are `len` of them, which a write under way adds to.
    pub(super) fn bytes_of(&self, len: usize) -> Vec<u8> {
        let end = Instant::now() + LIMIT;
        while self.out.len() < len && Instant::now() < end {
            thread::sleep(Duration::from_millis(2));
        }
        self.out.bytes()
    }
}

impl Write for Gated {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut shut = self.shut.0.lock().unwrap();
        while *shut {
            shut = self.shut.1.wait(shut).unwrap();
        }
        drop(shut);
        self.out.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A started `Kitty` writing through an open gate, with its start-up output cleared.
pub(super) fn started_gated() -> (Kitty, Gated, Stty, Sender<Incoming>) {
    let (stty, gate) = (Stty::new(), Gated::default());
    let (tx, incoming) = mpsc::channel();
    let (plain, _unused): (Parts, _) = parts(&gate.out, &stty);
    let parts = Parts {
        out: Box::new(gate.clone()),
        incoming,
        ..plain
    };
    scaled_replies(&tx);
    let mut kitty = Kitty::start(parts).unwrap();
    hurry(&mut kitty);
    gate.out.bytes.lock().unwrap().clear();
    (kitty, gate, stty, tx)
}

/// Gives up waiting for a write soon, so that a shut gate is found out at once.
fn hurry(kitty: &mut Kitty) {
    kitty.out.hurry(Duration::from_millis(20));
}

/// Runs `step` on another thread and fails, after opening `gate`, if it does not come back.
pub(super) fn returns<T: Send + 'static>(
    gate: &Gated,
    step: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (done, wait) = mpsc::channel();
    thread::spawn(move || done.send(step()));
    let came = wait.recv_timeout(LIMIT);
    if came.is_err() {
        gate.open();
    }
    came.expect("held up by a terminal that does not read")
}

/// The bytes that show `frames` one after another on a blank screen.
pub(super) fn shows(frames: &[&Frame]) -> Vec<u8> {
    let mut want = Vec::new();
    let mut prev = None;
    for &frame in frames {
        diff(prev, frame, CAPS, &mut want);
        prev = Some(frame);
    }
    want
}

pub(super) fn note() -> Notification {
    Notification {
        id: "n1".to_string(),
        title: "title".to_string(),
        body: "body".to_string(),
    }
}

pub(super) fn frames() -> [Frame; 3] {
    ['a', 'b', 'c'].map(|ch| Frame::new(4, 2, glyph(ch)))
}

/// Waits for the write under way to end.
pub(super) fn until_written(kitty: &mut Kitty) {
    let end = Instant::now() + LIMIT;
    while !kitty.ready() && Instant::now() < end {
        thread::sleep(Duration::from_millis(2));
    }
    assert!(kitty.ready(), "the write did not end");
}

/// Presents `frame` once the write under way has ended.
pub(super) fn present_when_read(kitty: &mut Kitty, frame: &Frame) {
    let end = Instant::now() + LIMIT;
    while !kitty.keeping_up() && Instant::now() < end {
        thread::sleep(Duration::from_millis(2));
    }
    kitty.present(frame).unwrap();
}

#[test]
fn frames_are_skipped_not_queued_and_input_goes_on_while_the_terminal_does_not_read() {
    let (mut kitty, gate, _stty, tx) = started_gated();
    let [a, b, c] = frames();
    gate.shut();
    let (held, first) = (a.clone(), b.clone());
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        assert!(!kitty.keeping_up());
        kitty.present(&first).unwrap();
        assert_eq!(kitty.last_present().bytes, 0);
        bytes(&tx, b"j");
        assert_eq!(kitty.poll_input(LIMIT), [Input::Key(Key::Char('j'))]);
        kitty
    });
    assert_eq!(gate.out.len(), 0);
    gate.open();
    present_when_read(&mut kitty, &c);
    let want = shows(&[&a, &c]);
    assert_eq!(gate.bytes_of(want.len()), want);
}

#[test]
fn a_notification_is_refused_while_the_terminal_does_not_read() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, ..] = frames();
    gate.shut();
    let held = a.clone();
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        let refused = kitty.notify(&note()).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::WouldBlock);
        kitty
    });
    gate.open();
    let end = Instant::now() + LIMIT;
    while !kitty.keeping_up() && Instant::now() < end {
        thread::sleep(Duration::from_millis(2));
    }
    kitty.notify(&note()).unwrap();
    let want = [shows(&[&a]), notification_bytes(&note()).unwrap()].concat();
    assert_eq!(gate.bytes_of(want.len()), want);
}

#[test]
fn the_exit_does_not_wait_for_a_terminal_that_does_not_read() {
    let (mut kitty, gate, stty, _tx) = started_gated();
    let [a, ..] = frames();
    gate.shut();
    let held = a.clone();
    returns(&gate, move || {
        kitty.present(&held).unwrap();
        drop(kitty);
    });
    assert_eq!(stty.calls().last().map(String::as_str), Some(SAVED));
    gate.open();
    let want = shows(&[&a]);
    assert_eq!(gate.bytes_of(want.len()), want);
}

#[test]
fn touched_cells_after_a_skipped_frame_bring_the_whole_screen_up_to_date() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, b, _] = frames();
    let mut snowed = b.clone();
    assert!(snowed.set(0, 0, glyph('*')));
    gate.shut();
    let (held, skipped) = (a.clone(), b.clone());
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        kitty.present(&skipped).unwrap();
        kitty
    });
    gate.open();
    let end = Instant::now() + LIMIT;
    while !kitty.keeping_up() && Instant::now() < end {
        thread::sleep(Duration::from_millis(2));
    }
    kitty.present_touched(&snowed, &[(0, 0)]).unwrap();
    let want = shows(&[&a, &snowed]);
    assert_eq!(gate.bytes_of(want.len()), want);
}

#[test]
fn a_write_that_fails_late_is_reported_by_the_next_present_which_then_repaints() {
    let (mut kitty, gate, _stty, _tx) = started_gated();
    let [a, b, _] = frames();
    gate.shut();
    let held = a.clone();
    let mut kitty = returns(&gate, move || {
        kitty.present(&held).unwrap();
        kitty
    });
    gate.out.fail.store(true, Ordering::Relaxed);
    gate.open();
    let end = Instant::now() + LIMIT;
    while !kitty.keeping_up() && Instant::now() < end {
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(kitty.present(&b).unwrap_err().to_string(), "closed");
    gate.out.fail.store(false, Ordering::Relaxed);
    kitty.present(&b).unwrap();
    let want = shows(&[&b]);
    assert_eq!(gate.bytes_of(want.len()), want);
}

#[test]
fn a_picture_that_moved_while_the_terminal_did_not_read_ends_up_where_it_is() {
    let dot = |x| Sprite {
        key: (1, 0),
        picture: Arc::new(Picture {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        }),
        x,
        y: 0,
        z: 0,
        clip: None,
    };
    let [a, b, c] = frames();
    // What a terminal that was never shown the middle frame and place is sent.
    let run = |stall: bool| {
        let (mut kitty, gate, _stty, tx) = started_gated();
        bytes(&tx, b"\x1b_Gi=31;OK\x1b\\\x1b[48;40;80;800;640t");
        assert_eq!(kitty.poll_input(LIMIT).len(), 1);
        kitty.set_sprites(vec![dot(0)]);
        if stall {
            gate.shut();
        }
        let (held, middle) = (a.clone(), b.clone());
        let mut kitty = returns(&gate, move || {
            kitty.present(&held).unwrap();
            if stall {
                kitty.set_sprites(vec![dot(8)]);
                kitty.present(&middle).unwrap();
            }
            kitty
        });
        gate.open();
        kitty.set_sprites(vec![dot(16)]);
        present_when_read(&mut kitty, &c);
        returns(&gate, move || drop(kitty));
        gate.out.bytes()
    };
    assert_eq!(run(true), run(false));
}
