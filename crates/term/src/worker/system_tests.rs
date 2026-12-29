//! Tests for `worker` that touch the machine or the rest of the adapter: the main socket's
//! words, `ps` and a hand-written `/proc` tree, `system_parts`, the panic hook's body and
//! `Kitty` handing its remote calls to a worker.

use super::tests::{FakeKitty, LS_A, Procs, WAIT, focused, switched, uid_of};
use super::{
    FOCUS_DEADLINE, RESTART, SWITCH_DEADLINE, Worker, WorkerParts, kitty_alive, ps_on_path,
    system_parts,
};
use crate::Terminal;
use crate::host::NO_SWITCHING;
use crate::kitty::{Kitty, Parts, put_back, put_back_once};
use crate::rc::Remote;
use crate::testutil::TempDir;
use crate::tty::{LEAVE, Runner, UNMARK, find_program};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

fn env_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

/// The main socket `system_parts` finds for `env`.
fn remote_of(env: &BTreeMap<String, String>, uid: u32) -> Result<Remote, String> {
    system_parts(env, uid, mpsc::channel().0).remote
}

#[test]
fn the_main_socket_asks_for_a_restart_when_ccworlds_own_kitty_does_not_listen() {
    let dir = TempDir::new("w-main");
    let tmp = dir.path().to_str().unwrap();
    let uid = uid_of(&dir);
    let inside = env_of(&[("KITTY_WINDOW_ID", "1"), ("TMPDIR", tmp)]);
    assert_eq!(remote_of(&inside, uid).unwrap_err(), RESTART);
    let outside = env_of(&[("TMPDIR", tmp)]);
    assert_eq!(remote_of(&outside, uid).unwrap_err(), NO_SWITCHING);
    let started_from_kitty = env_of(&[
        ("KITTY_WINDOW_ID", "1"),
        ("TERM_PROGRAM", "Apple_Terminal"),
        ("TMPDIR", tmp),
    ]);
    let err = remote_of(&started_from_kitty, uid).unwrap_err();
    assert_eq!(err, NO_SWITCHING);
    let bare_kitty = env_of(&[("TERM", "xterm-kitty"), ("TMPDIR", tmp)]);
    assert_eq!(
        remote_of(&bare_kitty, uid).unwrap_err(),
        "Enter cannot switch windows: kitty remote control socket not found; \
         `ccworld setup` shows what to add to kitty.conf"
    );
    assert!(RESTART.contains("`ccworld setup`"), "{RESTART}");
    let plain = dir.write("plain", "x");
    for name in ["KITTY_LISTEN_ON", "CCWORLD_KITTY_SOCKET"] {
        let value = format!("unix:{}", plain.display());
        let value = if name == "KITTY_LISTEN_ON" {
            value
        } else {
            plain.display().to_string()
        };
        let e = env_of(&[("KITTY_WINDOW_ID", "1"), (name, &value), ("TMPDIR", tmp)]);
        let err = remote_of(&e, uid).unwrap_err();
        assert!(err.contains("not a kitty socket of this user"), "{err}");
    }
    let sock = dir.path().join("sock");
    let _l = UnixListener::bind(&sock).unwrap();
    let ok = env_of(&[("CCWORLD_KITTY_SOCKET", sock.to_str().unwrap())]);
    assert_eq!(remote_of(&ok, uid).unwrap().path(), sock);
}

#[test]
fn kitty_alive_looks_in_proc_when_there_is_one() {
    let dir = TempDir::new("w-proc");
    fs::create_dir(dir.path().join("123")).unwrap();
    let no_ps = Some(Path::new("/nonexistent-ccw/ps"));
    assert!(kitty_alive(123, Some(dir.path()), no_ps));
    assert!(!kitty_alive(124, Some(dir.path()), no_ps));
}

#[test]
fn kitty_alive_asks_ps_without_proc() {
    let ps = find_program("ps", Some("/bin:/usr/bin"), &|p| p.is_file());
    assert!(kitty_alive(std::process::id(), None, ps.as_deref()));
    assert!(!kitty_alive(u32::MAX, None, ps.as_deref()));
}

#[test]
fn without_proc_or_ps_no_kitty_is_alive() {
    assert!(!kitty_alive(std::process::id(), None, None));
}

#[test]
fn ps_is_taken_from_an_absolute_path_entry_only() {
    let dir = TempDir::new("w-ps");
    let bin = dir.path().join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("ps"), "").unwrap();
    let rel = env_of(&[("PATH", "bin:.:")]);
    assert_eq!(ps_on_path(&rel), None);
    let path = format!("bin:{}:/nonexistent-ccw", bin.display());
    let abs = env_of(&[("PATH", path.as_str())]);
    assert_eq!(ps_on_path(&abs), Some(bin.join("ps")));
    assert_eq!(ps_on_path(&BTreeMap::new()), None);
}

#[test]
fn system_parts_take_tmpdir_from_the_env_and_the_default_deadlines() {
    let dir = TempDir::new("w-sys");
    let env = env_of(&[("TMPDIR", dir.path().to_str().unwrap())]);
    let (reply, _rx) = mpsc::channel();
    let parts = system_parts(&env, uid_of(&dir), reply);
    assert_eq!(parts.tmpdir, dir.path());
    assert_eq!(parts.focus_deadline, FOCUS_DEADLINE);
    assert_eq!(parts.switch_deadline, SWITCH_DEADLINE);
    assert!(parts.remote.is_err());
    assert_eq!(parts.own_uid, uid_of(&dir));
    let default = system_parts(&BTreeMap::new(), 0, mpsc::channel().0);
    assert_eq!(default.tmpdir, Path::new("/tmp"));
}

/// `stty` answering `-g` with `saved`; every call logged with its words joined by spaces.
#[derive(Clone, Default)]
struct Stty {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Runner for Stty {
    fn run(&self, args: &[&str]) -> io::Result<String> {
        self.calls.lock().unwrap().push(args.join(" "));
        Ok(if args == ["-g"] {
            "saved".into()
        } else {
            String::new()
        })
    }
}

#[test]
fn put_back_once_runs_once_and_only_on_its_own_thread() {
    let stty = Stty::default();
    let done = AtomicBool::new(false);
    let elsewhere = thread::spawn(|| thread::current().id()).join().unwrap();
    let mut out = Vec::new();
    put_back_once(&mut out, &stty, Some("500:5"), (&done, elsewhere));
    assert_eq!(out, Vec::<u8>::new());
    assert!(!done.load(Ordering::SeqCst));
    let here = thread::current().id();
    put_back_once(&mut out, &stty, Some("500:5"), (&done, here));
    assert_eq!(out, [LEAVE, UNMARK].concat());
    assert_eq!(*stty.calls.lock().unwrap(), ["500:5"]);
    put_back_once(&mut out, &stty, Some("500:5"), (&done, here));
    assert_eq!(out, [LEAVE, UNMARK].concat());
    assert_eq!(stty.calls.lock().unwrap().len(), 1);
}

#[test]
fn put_back_leaves_the_full_screen_and_restores_the_saved_mode() {
    let stty = Stty::default();
    let mut out = Vec::new();
    put_back(&mut out, &stty, Some("500:5"));
    assert_eq!(out, [LEAVE, UNMARK].concat());
    assert_eq!(*stty.calls.lock().unwrap(), ["500:5"]);
    let mut out = Vec::new();
    put_back(&mut out, &stty, None);
    assert_eq!(out, [LEAVE, UNMARK].concat());
    assert_eq!(stty.calls.lock().unwrap().len(), 1);
}

#[test]
fn kitty_routes_switches_and_focus_checks_to_its_worker() {
    let dir = TempDir::new("w-kitty");
    let kitty = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let (tx, incoming) = mpsc::channel();
    let parts = Parts {
        out: Box::new(io::sink()),
        incoming,
        runner: Box::new(Stty::default()),
        probe_timeout: Duration::ZERO,
        signalled: Arc::default(),
    };
    let procs = Procs::default().with(10, Some(3), Some(&kitty.path));
    let worker = Worker::spawn(WorkerParts {
        focus_deadline: FOCUS_DEADLINE,
        switch_deadline: SWITCH_DEADLINE,
        remote: Ok(kitty.remote()),
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(procs),
        own_uid: uid_of(&dir),
        reply: tx,
        now: Box::new(Instant::now),
    });
    let mut term = Kitty::start(parts).unwrap().with_worker(worker);
    assert_eq!(term.remote_status(), None);
    term.focus_session(10);
    assert_eq!(term.poll_input(WAIT), [switched(10, Ok(()))]);
    term.request_focused(&[10]);
    assert_eq!(term.poll_input(WAIT), [focused(&[10])]);
    term.request_visibility();
    let seen = crate::Input::Visibility { hidden: false };
    assert_eq!(term.poll_input(WAIT), [seen]);
}

#[test]
fn kitty_reports_its_workers_status() {
    let dir = TempDir::new("w-kitty-off");
    let (tx, incoming) = mpsc::channel();
    let parts = Parts {
        out: Box::new(io::sink()),
        incoming,
        runner: Box::new(Stty::default()),
        probe_timeout: Duration::ZERO,
        signalled: Arc::default(),
    };
    let worker = Worker::spawn(WorkerParts {
        focus_deadline: FOCUS_DEADLINE,
        switch_deadline: SWITCH_DEADLINE,
        remote: Err(RESTART.to_string()),
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(Procs::default()),
        own_uid: uid_of(&dir),
        reply: tx,
        now: Box::new(Instant::now),
    });
    let term = Kitty::start(parts).unwrap().with_worker(worker);
    assert_eq!(term.remote_status().as_deref(), Some(RESTART));
}
