//! Tests for focus checks of pids that kitty does or does not list in the window their
//! environment names: when start times are asked for, and in which order instances are.

use super::tests::{FakeKitty, LS_A, WAIT, focused, uid_of};
use super::{BACKOFF_START, FOCUS_DEADLINE, SWITCH_DEADLINE, Worker, WorkerParts};
use crate::Input;
use crate::kitty::Incoming;
use crate::locate::ProcessInfo;
use crate::testutil::TempDir;
use std::collections::HashMap;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Each pid's environment and start time, and what was asked: the pids of each start-time
/// read, and the pid of each environment read.
#[derive(Clone, Default)]
struct Table {
    procs: Arc<Mutex<HashMap<u32, (String, String)>>>,
    starts: Arc<Mutex<Vec<Vec<u32>>>>,
    environs: Arc<Mutex<Vec<u32>>>,
}

impl ProcessInfo for Table {
    fn environ(&self, pid: u32) -> Option<String> {
        self.environs.lock().unwrap().push(pid);
        self.procs.lock().unwrap().get(&pid).map(|p| p.0.clone())
    }

    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }

    fn started(&self, pids: &[u32], _end: Instant) -> HashMap<u32, String> {
        // As `ps`, which is not run for no pids.
        if !pids.is_empty() {
            self.starts.lock().unwrap().push(pids.to_vec());
        }
        let procs = self.procs.lock().unwrap();
        pids.iter()
            .filter_map(|p| Some((*p, procs.get(p)?.1.clone())))
            .collect()
    }
}

/// A worker whose main socket serves `LS_A`: window 3 has focus and holds shell 100;
/// window 4 holds shell 200 and, in its foreground, 201.
struct Rig {
    worker: Worker,
    rx: Receiver<Incoming>,
    kitty: FakeKitty,
    table: Table,
    clock: Arc<Mutex<Instant>>,
    dir: TempDir,
}

impl Rig {
    fn new(name: &str) -> Rig {
        let dir = TempDir::new(name);
        let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
        let (reply, rx) = mpsc::channel();
        let table = Table::default();
        let clock = Arc::new(Mutex::new(Instant::now()));
        let read = Arc::clone(&clock);
        let worker = Worker::spawn(WorkerParts {
            focus_deadline: FOCUS_DEADLINE,
            switch_deadline: SWITCH_DEADLINE,
            remote: Ok(kitty.remote()),
            tmpdir: dir.path().to_path_buf(),
            procs: Box::new(table.clone()),
            own_uid: uid_of(&dir),
            reply,
            now: Box::new(move || *read.lock().unwrap()),
        });
        Rig {
            worker,
            rx,
            kitty,
            table,
            clock,
            dir,
        }
    }

    /// `pid` is now the process that started at `start`, its environment naming `window`
    /// and the socket at `listen`.
    fn set_at(&self, pid: u32, window: Option<u32>, start: &str, listen: &Path) {
        let window = window.map_or_else(String::new, |w| format!(" KITTY_WINDOW_ID={w}"));
        let text = format!("claude{window} KITTY_LISTEN_ON=unix:{}", listen.display());
        let entry = (text, start.to_string());
        self.table.procs.lock().unwrap().insert(pid, entry);
    }

    /// `set_at` with the main socket.
    fn set(&self, pid: u32, window: Option<u32>, start: &str) {
        self.set_at(pid, window, start, &self.kitty.path);
    }

    fn ask(&self, pids: &[u32]) -> Input {
        self.worker.ask_focused(pids);
        match self.rx.recv_timeout(WAIT).unwrap() {
            Incoming::Reply(input) => input,
            Incoming::Bytes(b, _) => panic!("unexpected bytes {b:?}"),
        }
    }

    fn starts(&self) -> Vec<Vec<u32>> {
        self.table.starts.lock().unwrap().clone()
    }

    fn environs(&self) -> Vec<u32> {
        self.table.environs.lock().unwrap().clone()
    }
}

#[test]
fn no_start_time_is_read_for_a_pid_listed_in_the_window_its_env_names() {
    let rig = Rig::new("w-listed");
    rig.set(100, Some(3), "a");
    rig.set(201, Some(4), "a");
    for _ in 0..3 {
        assert_eq!(rig.ask(&[100, 201]), focused(&[100]));
    }
    assert_eq!(rig.starts(), [[100, 201]]);
    assert_eq!(rig.environs(), [100, 201]);
}

#[test]
fn pids_kitty_does_not_list_there_share_one_read_of_the_start_times() {
    let rig = Rig::new("w-listed-some");
    for pid in [10, 11, 100] {
        rig.set(pid, Some(3), "a");
    }
    for _ in 0..2 {
        assert_eq!(rig.ask(&[10, 11, 100]), focused(&[10, 11, 100]));
    }
    assert_eq!(rig.starts(), [[10, 11, 100], [10, 11, 100]]);
    assert_eq!(rig.environs(), [10, 11, 100]);
}

#[test]
fn a_reused_pid_listed_outside_the_window_its_env_named_is_read_again() {
    let rig = Rig::new("w-listed-moved");
    rig.set(100, Some(4), "a");
    assert_eq!(rig.ask(&[100]), focused(&[]));
    rig.set(100, Some(3), "b");
    assert_eq!(rig.ask(&[100]), focused(&[100]));
    assert_eq!(rig.starts(), [[100], [100]]);
    assert_eq!(rig.environs(), [100, 100]);
}

#[test]
fn an_env_naming_no_window_is_borne_out_by_any_window_listing_the_pid() {
    let rig = Rig::new("w-listed-any");
    rig.set(100, None, "a");
    rig.set(201, None, "a");
    for _ in 0..2 {
        assert_eq!(rig.ask(&[100, 201]), focused(&[100]));
    }
    assert_eq!(rig.starts(), [[100, 201]]);
}

#[test]
fn the_dead_socket_of_an_earlier_holder_of_a_pid_does_not_silence_checks() {
    let rig = Rig::new("w-listed-dead");
    let dead = rig.dir.path().join("dead");
    drop(UnixListener::bind(&dead).unwrap());
    rig.set_at(100, Some(3), "a", &dead);
    assert_eq!(rig.ask(&[100]), focused(&[]));
    *rig.clock.lock().unwrap() += BACKOFF_START;
    rig.set(100, Some(3), "b");
    assert_eq!(rig.ask(&[100]), focused(&[100]));
    assert_eq!(rig.ask(&[100]), focused(&[100]));
}

#[test]
fn a_hung_kitty_kept_for_a_later_pid_is_not_asked_before_an_earlier_pids() {
    let rig = Rig::new("w-listed-hung");
    let hung = rig.dir.path().join("hung");
    // Never accepted from, so an `ls` of it connects and waits out the deadline.
    let _listening = UnixListener::bind(&hung).unwrap();
    rig.set_at(500, Some(3), "a", &hung);
    assert_eq!(rig.ask(&[500]), focused(&[]));
    *rig.clock.lock().unwrap() += BACKOFF_START;
    rig.set(100, Some(3), "a");
    assert_eq!(rig.ask(&[100, 500]), focused(&[100]));
}
