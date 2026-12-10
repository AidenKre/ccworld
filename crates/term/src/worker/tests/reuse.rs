//! Tests for a pid that is reused by another session: between two switches, and between two
//! focus checks with no switch or pruning check in between.

use super::{FakeKitty, LS_A, WAIT, focused, switched, uid_of};
use crate::Input;
use crate::kitty::Incoming;
use crate::locate::ProcessInfo;
use crate::testutil::TempDir;
use crate::worker::{SWITCH_DEADLINE, Worker, WorkerParts};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Pid 10's environment and start time, which the test changes while the worker holds a
/// clone, and how often the environment was read.
#[derive(Clone, Default)]
struct Shared {
    env: Arc<Mutex<HashMap<u32, String>>>,
    start: Arc<Mutex<HashMap<u32, String>>>,
    environ_calls: Arc<AtomicUsize>,
}

impl ProcessInfo for Shared {
    fn environ(&self, pid: u32) -> Option<String> {
        self.environ_calls.fetch_add(1, Ordering::SeqCst);
        self.env.lock().unwrap().get(&pid).cloned()
    }

    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }

    fn started(&self, pids: &[u32], _end: Instant) -> HashMap<u32, String> {
        let start = self.start.lock().unwrap();
        pids.iter()
            .filter_map(|p| Some((*p, start.get(p)?.clone())))
            .collect()
    }
}

/// A worker over `LS_A`, where window 3 has focus, with pid 10 in window 3 of process "a".
struct Rig {
    worker: Worker,
    rx: Receiver<Incoming>,
    kitty: FakeKitty,
    shared: Shared,
    _dir: TempDir,
}

impl Rig {
    fn new(name: &str) -> Rig {
        let dir = TempDir::new(name);
        let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
        let (reply, rx) = mpsc::channel();
        let shared = Shared::default();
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
        let rig = Rig {
            worker,
            rx,
            kitty,
            shared,
            _dir: dir,
        };
        rig.set(3, "a");
        rig
    }

    /// Pid 10 is now in `window`, run by the process that started at `start`.
    fn set(&self, window: u32, start: &str) {
        let path = self.kitty.path.display();
        let text = format!("claude KITTY_WINDOW_ID={window} KITTY_LISTEN_ON=unix:{path}");
        self.shared.env.lock().unwrap().insert(10, text);
        self.shared.start.lock().unwrap().insert(10, start.into());
    }

    fn answer(&self) -> Input {
        match self.rx.recv_timeout(WAIT).unwrap() {
            Incoming::Reply(input) => input,
            Incoming::Bytes(b, _) => panic!("unexpected bytes {b:?}"),
        }
    }

    fn switch(&self) -> Input {
        self.worker.switch(10);
        self.answer()
    }

    fn ask(&self) -> Input {
        self.worker.ask_focused(&[10]);
        self.answer()
    }

    fn environ_calls(&self) -> usize {
        self.shared.environ_calls.load(Ordering::SeqCst)
    }
}

#[test]
fn a_switch_reads_the_window_of_a_pid_that_was_reused() {
    let rig = Rig::new("w-reuse");
    assert_eq!(rig.switch(), switched(10, Ok(())));
    rig.set(7, "a");
    assert_eq!(rig.switch(), switched(10, Ok(())));
    let bodies = rig.kitty.bodies();
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!(bodies[0].contains(r#""match":"id:3""#), "{bodies:?}");
    assert!(bodies[1].contains(r#""match":"id:7""#), "{bodies:?}");
}

#[test]
fn a_switch_stores_the_environment_it_read_for_the_next_focus_check() {
    let rig = Rig::new("w-reuse-store");
    assert_eq!(rig.switch(), switched(10, Ok(())));
    // The same process, so only the environment kept by the switch still says window 3.
    rig.set(7, "a");
    assert_eq!(rig.ask(), focused(&[10]));
    assert_eq!(rig.environ_calls(), 1);
}

#[test]
fn a_focus_check_reads_the_window_of_a_pid_that_was_reused() {
    let rig = Rig::new("w-reuse-focus");
    assert_eq!(rig.ask(), focused(&[10]));
    rig.set(7, "b");
    assert_eq!(rig.ask(), focused(&[]));
    assert_eq!(rig.environ_calls(), 2);
}

#[test]
fn a_focus_check_keeps_the_environment_while_the_process_is_the_same() {
    let rig = Rig::new("w-reuse-same");
    assert_eq!(rig.ask(), focused(&[10]));
    rig.set(7, "a");
    assert_eq!(rig.ask(), focused(&[10]));
    assert_eq!(rig.environ_calls(), 1);
}
