//! Tests for `worker`. Kitty is a fake socket served by a thread in a `TempDir`, other
//! processes a fake `ProcessInfo` that counts its calls, and the backoff clock a fake one
//! the test moves by hand. No test reaches a real kitty.
mod reuse;
mod walk;
use super::{
    BACKOFF_MAX, BACKOFF_START, FOCUS_DEADLINE, NO_WINDOW, STOPPED, SWITCH_DEADLINE, Worker,
    WorkerParts,
};
use crate::Input;
use crate::kitty::Incoming;
use crate::locate::ProcessInfo;
use crate::rc::Remote;
use crate::testutil::TempDir;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Window 3 has focus; window 4 (shell 200, foreground 201) does not.
pub(super) const LS_A: &str = r#"[{"id":1,"is_focused":true,"tabs":[{"id":2,"is_focused":true,"windows":[
  {"id":3,"is_focused":true,"pid":100},
  {"id":4,"is_focused":false,"pid":200,"foreground_processes":[{"pid":201}]}]}]}]"#;

/// Another instance, whose OS window lacks focus: its window 3 is not the focused one.
const LS_B: &str = r#"[{"id":1,"is_focused":false,"tabs":[{"id":2,"is_focused":true,"windows":[
  {"id":3,"is_focused":true,"pid":300}]}]}]"#;

/// Asking about this pid panics the worker thread.
const PANIC_PID: u32 = 666;

pub(super) const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(50);

pub(super) fn uid_of(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

/// A fake kitty listening at a path: logs every command body it receives and answers `ls`
/// with its list and anything else with a bare ok, after `delay`; while `silent`, it reads
/// and never answers.
pub(super) struct FakeKitty {
    pub(super) path: PathBuf,
    bodies: Arc<Mutex<Vec<String>>>,
    silent: Arc<AtomicBool>,
}

impl FakeKitty {
    pub(super) fn serve(path: PathBuf, ls: &'static str, delay: Duration) -> FakeKitty {
        let listener = UnixListener::bind(&path).unwrap();
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let silent = Arc::new(AtomicBool::new(false));
        let (log, hush) = (Arc::clone(&bodies), Arc::clone(&silent));
        thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.ends_with(b"\x1b\\") {
                    let n = stream.read(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let body = String::from_utf8_lossy(&buf).into_owned();
                let is_ls = body.contains(r#""cmd":"ls""#);
                log.lock().unwrap().push(body);
                if hush.load(Ordering::SeqCst) {
                    held.push(stream);
                    continue;
                }
                thread::sleep(delay);
                let data = if is_ls {
                    format!(r#","data":{ls}"#)
                } else {
                    String::new()
                };
                let reply = format!("\x1bP@kitty-cmd{{\"ok\":true{data}}}\x1b\\");
                stream.write_all(reply.as_bytes()).ok();
            }
        });
        FakeKitty {
            path,
            bodies,
            silent,
        }
    }

    pub(super) fn bodies(&self) -> Vec<String> {
        self.bodies.lock().unwrap().clone()
    }

    /// Waits until `n` commands arrived, then returns how many there are.
    fn count_after(&self, n: usize) -> usize {
        let begun = Instant::now();
        while self.bodies().len() < n && begun.elapsed() < WAIT {
            thread::sleep(Duration::from_millis(2));
        }
        self.bodies().len()
    }

    pub(super) fn remote(&self) -> Remote {
        Remote::new(self.path.clone(), fs::metadata(&self.path).unwrap().uid())
    }
}

/// Environments by pid, in `ps -E` form; parents by pid. Counts every call.
#[derive(Clone, Default)]
pub(super) struct Procs {
    envs: HashMap<u32, String>,
    parents: HashMap<u32, u32>,
    environ_calls: Arc<AtomicUsize>,
    parent_calls: Arc<AtomicUsize>,
}

impl Procs {
    pub(super) fn with(mut self, pid: u32, window: Option<u64>, listen: Option<&Path>) -> Procs {
        let mut text = "claude --resume".to_string();
        if let Some(w) = window {
            write!(text, " KITTY_WINDOW_ID={w}").unwrap();
        }
        if let Some(p) = listen {
            write!(text, " KITTY_LISTEN_ON=unix:{}", p.display()).unwrap();
        }
        self.envs.insert(pid, text);
        self
    }

    fn environs(&self) -> usize {
        self.environ_calls.load(Ordering::SeqCst)
    }

    fn parents(&self) -> usize {
        self.parent_calls.load(Ordering::SeqCst)
    }
}

impl ProcessInfo for Procs {
    fn environ(&self, pid: u32) -> Option<String> {
        assert_ne!(pid, PANIC_PID, "the fake is told to panic");
        self.environ_calls.fetch_add(1, Ordering::SeqCst);
        self.envs.get(&pid).cloned()
    }

    fn parent(&self, pid: u32, _end: Instant) -> Option<u32> {
        self.parent_calls.fetch_add(1, Ordering::SeqCst);
        self.parents.get(&pid).copied()
    }
}

/// A started worker, the channel its answers arrive on and its clock.
struct Rig {
    worker: Worker,
    rx: Receiver<Incoming>,
    clock: Arc<Mutex<Instant>>,
}

impl Rig {
    fn new(remote: Result<Remote, String>, dir: &TempDir, procs: &Procs) -> Rig {
        Rig::with_deadline(remote, dir, procs, Duration::from_millis(30))
    }

    fn with_deadline(
        remote: Result<Remote, String>,
        dir: &TempDir,
        procs: &Procs,
        focus_deadline: Duration,
    ) -> Rig {
        let (reply, rx) = mpsc::channel();
        let clock = Arc::new(Mutex::new(Instant::now()));
        let read = Arc::clone(&clock);
        let worker = Worker::spawn(WorkerParts {
            focus_deadline,
            switch_deadline: SWITCH_DEADLINE,
            remote,
            tmpdir: dir.path().to_path_buf(),
            procs: Box::new(procs.clone()),
            own_uid: uid_of(dir),
            reply,
            now: Box::new(move || *read.lock().unwrap()),
        });
        Rig { worker, rx, clock }
    }

    fn next(&self) -> Input {
        match self.rx.recv_timeout(WAIT).unwrap() {
            Incoming::Reply(input) => input,
            Incoming::Bytes(b, _) => panic!("unexpected bytes {b:?}"),
        }
    }

    fn nothing_more(&self) {
        assert!(self.rx.recv_timeout(QUIET).is_err());
    }

    fn ask(&self, pids: &[u32]) -> Input {
        self.worker.ask_focused(pids);
        self.next()
    }

    fn switch(&self, pid: u32) -> Input {
        self.worker.switch(pid);
        self.next()
    }

    fn advance(&self, by: Duration) {
        let mut now = self.clock.lock().unwrap();
        *now += by;
    }
}

pub(super) fn focused(pids: &[u32]) -> Input {
    Input::Focused {
        pids: pids.to_vec(),
    }
}

pub(super) fn switched(pid: u32, result: Result<(), &str>) -> Input {
    let result = result.map_err(str::to_string);
    Input::Switched { pid, result }
}

#[test]
fn the_defaults_are_pinned() {
    assert_eq!(FOCUS_DEADLINE, Duration::from_millis(250));
    assert_eq!(SWITCH_DEADLINE, Duration::from_secs(2));
    assert_eq!(BACKOFF_START, Duration::from_secs(30));
    assert_eq!(BACKOFF_MAX, Duration::from_secs(300));
}

#[test]
fn switch_focuses_the_window_named_in_the_env() {
    let dir = TempDir::new("w-switch");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let procs = Procs::default().with(10, Some(7), Some(&kitty.path));
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    assert_eq!(rig.switch(10), switched(10, Ok(())));
    let bodies = kitty.bodies();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert!(bodies[0].contains(r#""cmd":"focus-window""#), "{bodies:?}");
    assert!(bodies[0].contains(r#""match":"id:7""#), "{bodies:?}");
    assert_eq!(rig.worker.status(), None);
}

#[test]
fn switch_without_any_socket_answers_with_the_main_error() {
    let dir = TempDir::new("w-nosock");
    let procs = Procs::default().with(10, Some(7), None);
    let rig = Rig::new(Err("not found".to_string()), &dir, &procs);
    assert_eq!(rig.worker.status().as_deref(), Some("not found"));
    assert_eq!(rig.switch(10), switched(10, Err("not found")));
    assert_eq!(rig.worker.status().as_deref(), Some("not found"));
}

#[test]
fn switch_without_a_window_id_walks_up_to_the_shell() {
    let dir = TempDir::new("w-walk");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let mut procs = Procs::default().with(50, None, None);
    procs.parents.extend([(50, 40), (40, 200)]);
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    assert_eq!(rig.switch(50), switched(50, Ok(())));
    let bodies = kitty.bodies();
    assert!(bodies[0].contains(r#""cmd":"ls""#), "{bodies:?}");
    assert!(bodies[1].contains(r#""match":"id:4""#), "{bodies:?}");
    assert_eq!(procs.parents(), 2);
}

#[test]
fn switch_to_a_pid_in_no_window_fails_and_keeps_the_status() {
    let dir = TempDir::new("w-nowin");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let rig = Rig::new(Ok(kitty.remote()), &dir, &Procs::default());
    assert_eq!(rig.switch(60), switched(60, Err(NO_WINDOW)));
    assert_eq!(kitty.bodies().len(), 1);
    assert_eq!(rig.worker.status(), None);
}

#[test]
fn a_switch_through_its_own_socket_clears_the_status_while_that_pid_is_known() {
    let dir = TempDir::new("w-own");
    let own = FakeKitty::serve(dir.path().join("own"), LS_A, Duration::ZERO);
    let procs = Procs::default()
        .with(10, Some(5), Some(&own.path))
        .with(11, Some(6), None);
    let rig = Rig::new(Err("no main".to_string()), &dir, &procs);
    assert_eq!(rig.switch(10), switched(10, Ok(())));
    assert!(own.bodies()[0].contains(r#""match":"id:5""#));
    assert_eq!(rig.worker.status(), None);
    assert_eq!(rig.switch(11), switched(11, Err("no main")));
    assert_eq!(rig.worker.status(), None);
    assert_eq!(rig.ask(&[11]), focused(&[]));
    assert_eq!(rig.worker.status().as_deref(), Some("no main"));
}

#[test]
fn a_focus_check_that_finds_an_own_socket_clears_the_status() {
    let dir = TempDir::new("w-own-ask");
    let own = FakeKitty::serve(dir.path().join("own"), LS_A, Duration::ZERO);
    let procs = Procs::default().with(10, Some(3), Some(&own.path));
    let rig = Rig::new(Err("several".to_string()), &dir, &procs);
    assert_eq!(rig.worker.status().as_deref(), Some("several"));
    assert_eq!(rig.ask(&[10]), focused(&[10]));
    assert_eq!(rig.worker.status(), None);
}

#[test]
fn an_untrusted_listen_address_gives_way_to_the_main_socket() {
    let dir = TempDir::new("w-untrusted");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let file = dir.write("plain", "not a socket");
    // Pid 100 is the shell of window 3 of the main instance; its own id 7 is not trusted
    // there.
    let procs = Procs::default().with(100, Some(7), Some(&file));
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    assert_eq!(rig.switch(100), switched(100, Ok(())));
    let bodies = kitty.bodies();
    assert!(bodies[0].contains(r#""cmd":"ls""#), "{bodies:?}");
    assert!(bodies[1].contains(r#""match":"id:3""#), "{bodies:?}");
}

#[test]
fn ask_focused_answers_with_the_pids_whose_window_has_focus() {
    let dir = TempDir::new("w-focus");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let procs = Procs::default()
        .with(10, Some(3), Some(&kitty.path))
        .with(11, Some(4), Some(&kitty.path))
        .with(12, None, None)
        .with(100, None, None);
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    assert_eq!(rig.ask(&[11, 10, 12, 100]), focused(&[10, 100]));
    assert_eq!(kitty.bodies().len(), 1);
}

#[test]
fn each_pid_is_checked_against_the_ls_of_its_own_instance() {
    let dir = TempDir::new("w-inst");
    let a = FakeKitty::serve(dir.path().join("a"), LS_A, Duration::ZERO);
    let b = FakeKitty::serve(dir.path().join("b"), LS_B, Duration::ZERO);
    let procs = Procs::default()
        .with(10, Some(3), Some(&a.path))
        .with(11, Some(3), Some(&b.path))
        .with(12, Some(3), Some(&b.path));
    let rig = Rig::new(Err("several".to_string()), &dir, &procs);
    assert_eq!(rig.switch(10), switched(10, Ok(())));
    assert_eq!(rig.ask(&[10, 11, 12]), focused(&[10]));
    assert_eq!(a.bodies().len(), 2);
    assert_eq!(b.bodies().len(), 1);
}

#[test]
fn a_second_ask_while_one_is_in_flight_is_dropped() {
    let dir = TempDir::new("w-inflight");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, QUIET);
    let procs = Procs::default().with(10, Some(3), Some(&kitty.path));
    // Wide enough for the delayed reply.
    let rig = Rig::with_deadline(Ok(kitty.remote()), &dir, &procs, SWITCH_DEADLINE);
    rig.worker.ask_focused(&[10]);
    rig.worker.ask_focused(&[10]);
    assert_eq!(rig.next(), focused(&[10]));
    rig.nothing_more();
    assert_eq!(kitty.bodies().len(), 1);
    assert_eq!(rig.ask(&[10]), focused(&[10]));
}

#[test]
fn ask_focused_without_any_route_is_answered_empty() {
    let dir = TempDir::new("w-off");
    let procs = Procs::default().with(10, Some(3), None);
    let rig = Rig::new(Err("off".to_string()), &dir, &procs);
    assert_eq!(rig.ask(&[10]), focused(&[]));
    assert_eq!(procs.environs(), 1);
    assert_eq!(rig.worker.status().as_deref(), Some("off"));
}

#[test]
fn each_env_is_read_once_while_its_pid_is_asked_about() {
    let dir = TempDir::new("w-cache");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let mut procs = Procs::default();
    for pid in 1..=9 {
        procs = procs.with(pid, Some(u64::from(pid) + 10), None);
    }
    // Pid 99 has no kitty environment: read once all the same.
    let pids: Vec<u32> = (1..=9).chain([99]).collect();
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    for _ in 0..60 {
        assert_eq!(rig.ask(&pids), focused(&[]));
    }
    assert_eq!(procs.environs(), 10);
    assert_eq!(procs.parents(), 0);
    assert_eq!(rig.ask(&pids[1..]), focused(&[]));
    assert_eq!(procs.environs(), 10);
    assert_eq!(rig.ask(&pids), focused(&[]));
    assert_eq!(procs.environs(), 11);
}

#[test]
fn a_failed_check_silences_checks_for_a_doubling_while_up_to_the_cap() {
    let dir = TempDir::new("w-backoff");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    kitty.silent.store(true, Ordering::SeqCst);
    let procs = Procs::default().with(10, Some(3), None);
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    assert_eq!(rig.ask(&[10]), focused(&[]));
    assert_eq!(kitty.count_after(1), 1);
    for secs in [30, 60, 120, 240, 300, 300] {
        let calls = kitty.bodies().len();
        rig.advance(Duration::from_secs(secs - 1));
        // The worker handles one request at a time and calls kitty before it answers, so
        // once the second answer is here the first ask has made any call it was going to.
        assert_eq!(rig.ask(&[10]), focused(&[]));
        assert_eq!(rig.ask(&[10]), focused(&[]));
        assert_eq!(kitty.bodies().len(), calls, "called before {secs} s");
        rig.advance(Duration::from_secs(1));
        assert_eq!(rig.ask(&[10]), focused(&[]));
        assert_eq!(
            kitty.count_after(calls + 1),
            calls + 1,
            "no call at {secs} s"
        );
    }
}

#[test]
fn a_good_check_resets_the_backoff() {
    let dir = TempDir::new("w-reset");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    kitty.silent.store(true, Ordering::SeqCst);
    let procs = Procs::default().with(10, Some(3), Some(&kitty.path));
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    assert_eq!(rig.ask(&[10]), focused(&[]));
    rig.advance(BACKOFF_START);
    kitty.silent.store(false, Ordering::SeqCst);
    assert_eq!(rig.ask(&[10]), focused(&[10]));
    kitty.silent.store(true, Ordering::SeqCst);
    assert_eq!(rig.ask(&[10]), focused(&[]));
    let calls = kitty.count_after(3);
    rig.advance(BACKOFF_START);
    assert_eq!(rig.ask(&[10]), focused(&[]));
    assert_eq!(kitty.count_after(calls + 1), calls + 1);
}

#[test]
fn a_switch_is_tried_while_focus_checks_are_silenced() {
    let dir = TempDir::new("w-switch-quiet");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    kitty.silent.store(true, Ordering::SeqCst);
    let procs = Procs::default().with(10, Some(3), Some(&kitty.path));
    let rig = Rig::new(Ok(kitty.remote()), &dir, &procs);
    assert_eq!(rig.ask(&[10]), focused(&[]));
    kitty.silent.store(false, Ordering::SeqCst);
    assert_eq!(rig.switch(10), switched(10, Ok(())));
}

#[test]
fn the_main_socket_is_not_asked_about_another_instances_window_id() {
    let dir = TempDir::new("w-xinst");
    // The main socket is instance A, whose window 3 has focus. Pid 300 sits in window 3 of
    // an instance with no socket.
    let a = FakeKitty::serve(dir.path().join("a"), LS_A, Duration::ZERO);
    let procs = Procs::default().with(300, Some(3), None);
    let rig = Rig::new(Ok(a.remote()), &dir, &procs);
    assert_eq!(rig.ask(&[300]), focused(&[]));
    assert_eq!(rig.switch(300), switched(300, Err(NO_WINDOW)));
    let bodies = a.bodies();
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!(
        bodies.iter().all(|b| b.contains(r#""cmd":"ls""#)),
        "{bodies:?}"
    );
}

#[test]
fn a_panicking_worker_frees_the_slot_and_says_it_stopped() {
    let dir = TempDir::new("w-panic");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let rig = Rig::new(Ok(kitty.remote()), &dir, &Procs::default());
    rig.worker.ask_focused(&[PANIC_PID]);
    let begun = Instant::now();
    while rig.worker.status().is_none() && begun.elapsed() < WAIT {
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(rig.worker.status().as_deref(), Some(STOPPED));
    assert!(!rig.worker.in_flight.load(Ordering::SeqCst));
    assert_eq!(rig.switch(10), switched(10, Err(STOPPED)));
    rig.worker.ask_focused(&[10]);
    rig.nothing_more();
}
