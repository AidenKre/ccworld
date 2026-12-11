//! Tests for the worker's check of whether this process's own tab is hidden, against the fake
//! kitty of `worker::tests`.

use super::tests::{FakeKitty, WAIT, uid_of};
use super::{SWITCH_DEADLINE, Worker, WorkerParts};
use crate::Input;
use crate::kitty::Incoming;
use crate::locate::SystemProcesses;
use crate::rc::Remote;
use crate::testutil::TempDir;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// A worker whose main socket is `remote`.
fn worker(remote: Result<Remote, String>, dir: &TempDir) -> (Worker, Receiver<Incoming>) {
    let (reply, rx) = mpsc::channel();
    let worker = Worker::spawn(WorkerParts {
        focus_deadline: WAIT,
        switch_deadline: SWITCH_DEADLINE,
        remote,
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(SystemProcesses::new(false, None)),
        own_uid: uid_of(dir),
        reply,
        now: Box::new(Instant::now),
    });
    (worker, rx)
}

fn answer(rx: &Receiver<Incoming>) -> Input {
    match rx.recv_timeout(WAIT).unwrap() {
        Incoming::Reply(input) => input,
        Incoming::Bytes(b, _) => panic!("unexpected bytes {b:?}"),
    }
}

#[test]
fn this_process_behind_another_tab_is_hidden_and_one_question_is_in_flight() {
    let dir = TempDir::new("hidden");
    let ls = format!(
        r#"[{{"id":1,"tabs":[{{"id":2,"is_active":false,"windows":[{{"id":3,"pid":{}}}]}},
          {{"id":4,"is_active":true,"windows":[{{"id":5,"pid":1}}]}}]}}]"#,
        std::process::id()
    );
    let slow = Duration::from_millis(100);
    let kitty = FakeKitty::serve(dir.path().join("main"), ls.leak(), slow);
    let (worker, rx) = worker(Ok(kitty.remote()), &dir);
    worker.ask_hidden();
    worker.ask_hidden();
    let hidden = Input::Visibility { hidden: true };
    assert_eq!(answer(&rx), hidden);
    assert_eq!(kitty.bodies().len(), 1, "the second ask was dropped");
    worker.ask_hidden();
    assert_eq!(
        answer(&rx),
        hidden,
        "an answered question can be asked again"
    );
}

#[test]
fn without_a_socket_or_a_readable_answer_it_is_not_hidden() {
    let dir = TempDir::new("hidden-unsure");
    let kitty = FakeKitty::serve(dir.path().join("main"), r#""[{""#, Duration::ZERO);
    for remote in [Err("no socket".to_owned()), Ok(kitty.remote())] {
        let (worker, rx) = worker(remote, &dir);
        worker.ask_hidden();
        assert_eq!(answer(&rx), Input::Visibility { hidden: false });
    }
}
