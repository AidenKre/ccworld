//! Test for a pid that is reused by another session between two switches.

use super::{FakeKitty, LS_A, WAIT, focused, switched, uid_of};
use crate::Input;
use crate::kitty::Incoming;
use crate::locate::ProcessInfo;
use crate::testutil::TempDir;
use crate::worker::{SWITCH_DEADLINE, Worker, WorkerParts};
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Environments by pid that the test can change while the worker holds a clone.
#[derive(Clone, Default)]
struct Shared(Arc<Mutex<HashMap<u32, String>>>);

impl ProcessInfo for Shared {
    fn environ(&self, pid: u32) -> Option<String> {
        self.0.lock().unwrap().get(&pid).cloned()
    }

    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }
}

#[test]
fn a_switch_reads_the_window_of_a_pid_that_was_reused() {
    let dir = TempDir::new("w-reuse");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let shared = Shared::default();
    let set = |window: u32| {
        let path = kitty.path.display();
        let text = format!("claude KITTY_WINDOW_ID={window} KITTY_LISTEN_ON=unix:{path}");
        shared.0.lock().unwrap().insert(10, text);
    };
    set(3);
    let (reply, rx) = mpsc::channel();
    let worker = Worker::spawn(WorkerParts {
        focus_deadline: Duration::from_millis(30),
        switch_deadline: SWITCH_DEADLINE,
        remote: Ok(kitty.remote()),
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(shared.clone()),
        own_uid: uid_of(&dir),
        reply,
        now: Box::new(Instant::now),
    });
    let answer = || -> Input {
        match rx.recv_timeout(WAIT).unwrap() {
            Incoming::Reply(input) => input,
            Incoming::Bytes(b) => panic!("unexpected bytes {b:?}"),
        }
    };
    let switch = || -> Input {
        worker.switch(10);
        answer()
    };
    assert_eq!(switch(), switched(10, Ok(())));
    set(7);
    assert_eq!(switch(), switched(10, Ok(())));
    let bodies = kitty.bodies();
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!(bodies[0].contains(r#""match":"id:3""#), "{bodies:?}");
    assert!(bodies[1].contains(r#""match":"id:7""#), "{bodies:?}");
}

#[test]
fn a_switch_stores_the_environment_it_read_for_the_next_focus_check() {
    let dir = TempDir::new("w-reuse-store");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let shared = Shared::default();
    let set = |window: u32| {
        let path = kitty.path.display();
        let text = format!("claude KITTY_WINDOW_ID={window} KITTY_LISTEN_ON=unix:{path}");
        shared.0.lock().unwrap().insert(10, text);
    };
    set(3);
    let (reply, rx) = mpsc::channel();
    let worker = Worker::spawn(WorkerParts {
        focus_deadline: Duration::from_millis(30),
        switch_deadline: SWITCH_DEADLINE,
        remote: Ok(kitty.remote()),
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(shared.clone()),
        own_uid: uid_of(&dir),
        reply,
        now: Box::new(Instant::now),
    });
    let answer = || match rx.recv_timeout(WAIT).unwrap() {
        Incoming::Reply(input) => input,
        Incoming::Bytes(b) => panic!("unexpected bytes {b:?}"),
    };
    worker.switch(10);
    assert_eq!(answer(), switched(10, Ok(())));
    // Window 3 is the focused one in `LS_A`: only the environment kept by the switch says 3.
    set(7);
    worker.ask_focused(&[10]);
    assert_eq!(answer(), focused(&[10]));
}
