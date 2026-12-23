//! Tests for a tty that another program left non-blocking: writes to it fail with
//! `WouldBlock` while its buffer is full.

use super::{Out, SAVED, Stty, glyph, parts, scaled_replies};
use crate::diff::diff;
use crate::graphics::QUERY;
use crate::kitty::{Incoming, Kitty, Parts};
use crate::notify::notification_bytes;
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE, MARK, UNMARK};
use crate::{Frame, Notification, Terminal};
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;

/// Says `WouldBlock` to the first `left` writes and flushes, then takes everything, like a
/// buffered writer on a non-blocking tty.
#[derive(Clone)]
struct Busy {
    out: Out,
    left: Arc<AtomicU32>,
}

impl Write for Busy {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.block()?;
        self.out.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.block()
    }
}

impl Busy {
    fn block(&self) -> io::Result<()> {
        let blocked = self
            .left
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok();
        if blocked {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(())
    }
}

/// A started `Kitty` writing through a `Busy` that is not yet blocking.
fn started_busy() -> (Kitty, Busy, Stty, Sender<Incoming>) {
    started_busy_with(0)
}

/// A started `Kitty` writing through a `Busy` that blocks `left` times from the start.
fn started_busy_with(left: u32) -> (Kitty, Busy, Stty, Sender<Incoming>) {
    let (stty, out) = (Stty::new(), Out::default());
    let busy = Busy {
        out,
        left: Arc::new(AtomicU32::new(left)),
    };
    let (tx, incoming) = std::sync::mpsc::channel();
    let (plain, _unused): (Parts, _) = parts(&busy.out, &stty);
    let parts = Parts {
        out: Box::new(busy.clone()),
        incoming,
        ..plain
    };
    scaled_replies(&tx);
    let kitty = Kitty::start(parts).unwrap();
    (kitty, busy, stty, tx)
}

#[test]
fn drop_still_writes_leave_when_the_tty_would_block_at_first() {
    let (kitty, busy, stty, _tx) = started_busy();
    busy.left.store(3, Ordering::SeqCst);
    drop(kitty);
    assert_eq!(
        busy.out.bytes(),
        [ENTER, MARK, QUERY, PROBE, LEAVE, UNMARK].concat()
    );
    assert_eq!(stty.calls().last().map(String::as_str), Some(SAVED));
}

#[test]
fn a_frame_is_presented_whole_when_the_tty_would_block_at_first() {
    let (mut kitty, busy, _stty, _tx) = started_busy();
    busy.out.bytes.lock().unwrap().clear();
    busy.left.store(2, Ordering::SeqCst);
    let frame = Frame::new(2, 1, glyph('x'));
    kitty.present(&frame).unwrap();
    let mut want = Vec::new();
    diff(None, &frame, kitty.caps(), &mut want);
    assert_eq!(busy.out.bytes(), want);
}

#[test]
fn start_writes_enter_and_the_probe_when_the_tty_would_block_at_first() {
    let (_kitty, busy, _stty, _tx) = started_busy_with(3);
    assert_eq!(busy.out.bytes(), [ENTER, MARK, QUERY, PROBE].concat());
}

#[test]
fn a_notification_and_the_next_frame_arrive_whole_and_in_order_when_the_tty_would_block() {
    let (mut kitty, busy, _stty, _tx) = started_busy();
    busy.out.bytes.lock().unwrap().clear();
    busy.left.store(3, Ordering::SeqCst);
    let note = Notification {
        id: "n1".to_string(),
        title: "t".repeat(1500),
        body: "b".to_string(),
    };
    kitty.notify(&note).unwrap();
    let sent = busy.out.bytes();
    assert_eq!(sent, notification_bytes(&note).unwrap());
    busy.left.store(2, Ordering::SeqCst);
    let frame = Frame::new(2, 1, glyph('x'));
    kitty.present(&frame).unwrap();
    let mut want = Vec::new();
    diff(None, &frame, kitty.caps(), &mut want);
    assert_eq!(busy.out.bytes().get(sent.len()..).unwrap(), want);
}
