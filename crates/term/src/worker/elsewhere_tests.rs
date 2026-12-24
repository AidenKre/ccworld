//! Tests for what a switch answers in a terminal that cannot switch windows.

use super::tests::{WAIT, switched, uid_of};
use super::{SWITCH_DEADLINE, Worker, WorkerParts};
use crate::Input;
use crate::host::{NO_SWITCHING, runs_on};
use crate::kitty::Incoming;
use crate::locate::ProcessInfo;
use crate::testutil::TempDir;
use std::sync::mpsc;
use std::time::Instant;

/// A process table of one session, pid 11 on `ttys004`, in no kitty.
struct OneSession;

impl ProcessInfo for OneSession {
    fn environ(&self, _pid: u32) -> Option<String> {
        Some("claude".to_string())
    }

    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }

    fn tty(&self, pid: u32) -> Option<String> {
        (pid == 11).then(|| "ttys004".to_string())
    }
}

/// The answer to a switch to `pid` with no main socket, for the reason `why`.
fn answer(why: &str, pid: u32) -> Input {
    let dir = TempDir::new("w-elsewhere");
    let (reply, rx) = mpsc::channel();
    let worker = Worker::spawn(WorkerParts {
        focus_deadline: super::FOCUS_DEADLINE,
        switch_deadline: SWITCH_DEADLINE,
        remote: Err(why.to_string()),
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(OneSession),
        own_uid: uid_of(&dir),
        reply,
        now: Box::new(Instant::now),
    });
    worker.switch(pid);
    match rx.recv_timeout(WAIT).unwrap() {
        Incoming::Reply(input) => input,
        Incoming::Bytes(bytes, _) => panic!("unexpected bytes {bytes:?}"),
    }
}

#[test]
fn a_switch_that_cannot_be_made_says_where_the_session_runs() {
    let want = runs_on(Some("ttys004"), 11);
    assert_eq!(answer(NO_SWITCHING, 11), switched(11, Err(&want)));
    let want = runs_on(None, 12);
    assert_eq!(answer(NO_SWITCHING, 12), switched(12, Err(&want)));
}

#[test]
fn another_reason_for_no_socket_is_given_as_it_is() {
    assert_eq!(answer("broken", 11), switched(11, Err("broken")));
}
