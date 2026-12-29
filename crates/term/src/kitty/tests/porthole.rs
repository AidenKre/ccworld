//! The adapter hands the porthole's calls on. No socket leads anywhere, so each call is told
//! apart by how it is refused.

use std::path::PathBuf;
use std::time::Instant;

use super::*;
use crate::locate::ProcessInfo;
use crate::porthole::{MOVED, Porthole, PortholeParts, REMOTE_IS_OFF, Scroll};

struct NoProcs;

impl ProcessInfo for NoProcs {
    fn environ(&self, _pid: u32) -> Option<String> {
        None
    }

    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }
}

#[test]
fn a_read_and_a_scroll_reach_the_porthole() {
    let (reply, replies) = mpsc::channel();
    let porthole = Porthole::new(PortholeParts {
        remote: None,
        tmpdir: PathBuf::new(),
        procs: Box::new(NoProcs),
        own_uid: 0,
        reply,
        deadline: Duration::from_millis(100),
        settle: Duration::from_millis(10),
    });
    let (kitty, _out, _tx) = started();
    let mut kitty = kitty.with_porthole(porthole);
    assert!(kitty.reaches_screens());
    let next = || match replies.recv_timeout(Duration::from_secs(5)).unwrap() {
        Incoming::Reply(input) => input,
        other @ Incoming::Bytes(..) => panic!("{other:?}"),
    };
    kitty.request_screen(7);
    let result = Err(REMOTE_IS_OFF);
    assert_eq!(next(), Input::Screen { pid: 7, result });
    kitty.scroll_screen(7, 1, Scroll::LineUp);
    let why = MOVED;
    assert_eq!(next(), Input::SendFailed { pid: 7, why });
}

#[test]
fn typing_asks_for_every_key_once_and_gives_it_back_once() {
    let (mut kitty, out, _tx) = started();
    let written = || std::mem::take(&mut *out.bytes.lock().unwrap());
    kitty.set_typing(false);
    assert_eq!(written(), b"");
    kitty.set_typing(true);
    kitty.set_typing(true);
    assert_eq!(written(), b"\x1b[>1u\x1b[?1006h\x1b[?1000h");
    kitty.set_typing(false);
    kitty.set_typing(false);
    assert_eq!(written(), b"\x1b[?1000l\x1b[?1006l\x1b[<u");
}
