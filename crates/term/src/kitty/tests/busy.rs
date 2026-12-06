//! Tests for a tty that another program left non-blocking: writes to it fail with
//! `WouldBlock` while its buffer is full.

use super::{Out, SAVED, Stty, glyph, parts, scaled_replies};
use crate::diff::diff;
use crate::kitty::{Incoming, Kitty, Parts};
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE};
use crate::{Frame, Terminal};
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;

/// Says `WouldBlock` to the first `left` writes, then takes everything.
#[derive(Clone)]
struct Busy {
    out: Out,
    left: Arc<AtomicU32>,
}

impl Write for Busy {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let blocked = self
            .left
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok();
        if blocked {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.out.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A started `Kitty` writing through a `Busy` that is not yet blocking.
fn started_busy() -> (Kitty, Busy, Stty, Sender<Incoming>) {
    let (stty, out) = (Stty::new(), Out::default());
    let busy = Busy {
        out,
        left: Arc::default(),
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
    assert_eq!(busy.out.bytes(), [ENTER, PROBE, LEAVE].concat());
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
