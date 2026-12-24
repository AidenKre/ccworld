//! Tests for `run_command`: every branch, in-process, over a fake terminal and in-memory stdio.

use super::*;
use crate::app::fake::FakeTerminal;
use crate::testutil::TempDir;
use ccworld_term::{Caps, Frame, Input, Key, Notification};
use std::cell::{Cell, RefCell};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::rc::Rc;
use std::time::Duration;

/// A terminal the test can look into after `run_command` has dropped it.
#[derive(Clone)]
struct Shared {
    term: Rc<RefCell<FakeTerminal>>,
    log: Rc<RefCell<Vec<&'static str>>>,
    live: Rc<()>,
    /// A file written when a frame is shown, for another process to see.
    shown: Option<PathBuf>,
}

impl Terminal for Shared {
    fn size(&self) -> (u16, u16) {
        self.term.borrow().size()
    }
    fn caps(&self) -> Caps {
        self.term.borrow().caps()
    }
    fn poll_input(&mut self, t: Duration) -> Vec<Input> {
        self.term.borrow_mut().poll_input(t)
    }
    fn present(&mut self, f: &Frame) -> io::Result<()> {
        if self.term.borrow().remote.as_deref() == Some("break") {
            return Err(io::Error::other("screen gone"));
        }
        if let Some(shown) = &self.shown {
            fs::write(shown, "")?;
        }
        self.term.borrow_mut().present(f)
    }
    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        self.term.borrow_mut().notify(n)
    }
    fn focus_session(&mut self, pid: u32) {
        self.term.borrow_mut().focus_session(pid);
    }
    fn request_focused(&mut self, pids: &[u32]) {
        self.term.borrow_mut().request_focused(pids);
    }
    fn remote_status(&self) -> Option<String> {
        None
    }
    fn signalled(&self) -> Option<i32> {
        self.term.borrow().signalled()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // The test holds one handle and `run_command` the other.
        if Rc::strong_count(&self.live) == 2 {
            self.log.borrow_mut().push("terminal restored");
        }
    }
}

/// A writer that notes in the shared log when something is written to it.
struct Logged(Rc<RefCell<Vec<&'static str>>>, Vec<u8>);

impl Write for Logged {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().push("stderr written");
        self.1.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A home directory with its settings, and the environment pointing at it.
struct World {
    dir: TempDir,
    uid: u32,
}

impl World {
    fn new() -> World {
        let dir = TempDir::new("commands");
        let uid = fs::metadata(dir.path()).unwrap().uid();
        // A repository of its own, so that no rule file outside the test is looked at.
        dir.write(".git/HEAD", "");
        World { dir, uid }
    }

    fn env(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("HOME".to_string(), self.dir.path().display().to_string()),
            ("TMPDIR".to_string(), "/scratch-temp".to_string()),
            ("PATH".to_string(), "/bin:/usr/bin".to_string()),
        ])
    }

    fn state(&self) -> PathBuf {
        self.dir.path().join(".local/state/ccworld")
    }
}

/// What a command wrote and returned.
struct Done {
    code: u8,
    out: String,
    err: String,
    /// The signal `end_by_signal` was asked to end the process with.
    ended: Option<i32>,
}

fn no_terminal(_: &OpenArgs) -> io::Result<Box<dyn Terminal>> {
    Err(io::Error::other("open must not be called"))
}

fn run_with(
    env: BTreeMap<String, String>,
    uid: u32,
    stdin: &mut dyn Read,
    ttys: bool,
    open: OpenFn,
    args: &[&str],
) -> Done {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = || 1_700_000_000_000;
    let ended = Cell::new(None);
    let mut ctx = Ctx {
        env,
        stdin,
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::from("/opt/bin/ccworld"),
        uid,
        stdin_tty: ttys,
        stdout_tty: ttys,
        proc_exists: false,
        open,
        end_by_signal: &|signo| ended.set(Some(signo)),
    };
    let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let code = run_args(&args, &mut ctx);
    Done {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
        ended: ended.get(),
    }
}

fn run(w: &World, stdin: &str, args: &[&str]) -> Done {
    run_with(
        w.env(),
        w.uid,
        &mut stdin.as_bytes(),
        false,
        &no_terminal,
        args,
    )
}

fn script(inputs: Vec<Vec<Input>>) -> Shared {
    Shared {
        term: Rc::new(RefCell::new(FakeTerminal {
            size: (80, 24),
            inputs: inputs.into(),
            ..FakeTerminal::default()
        })),
        log: Rc::default(),
        live: Rc::default(),
        shown: None,
    }
}

fn quit_after_one_tick() -> Vec<Vec<Input>> {
    vec![vec![], vec![Input::Key(Key::Char('q'))]]
}

fn run_on_terminal(w: &World, shared: &Shared) -> Done {
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(shared.clone())) };
    run_with(w.env(), w.uid, &mut io::empty(), true, &open, &[])
}

#[test]
fn version_prints_one_line() {
    let w = World::new();
    let done = run(&w, "", &["--version"]);
    assert_eq!(
        done.out,
        format!(
            "ccworld {} ({})\n",
            env!("CARGO_PKG_VERSION"),
            crate::build::BUILD
        )
    );
    assert_eq!(done.code, 0);
}

#[test]
fn help_prints_version_and_usage() {
    let w = World::new();
    let done = run(&w, "", &["help"]);
    assert!(done.out.starts_with("ccworld "));
    assert!(done.out.ends_with(&format!("{USAGE}\n")));
    assert_eq!(done.code, 0);
}

#[test]
fn run_without_terminals_prints_usage_and_does_not_open() {
    let w = World::new();
    let done = run(&w, "", &[]);
    assert!(done.out.contains(USAGE));
    assert_eq!((done.code, done.err.as_str()), (0, ""));
}

#[test]
fn run_shows_one_frame_then_quits_on_q() {
    let w = World::new();
    let shared = script(quit_after_one_tick());
    let done = run_on_terminal(&w, &shared);
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (0, "", "")
    );
    assert_eq!(shared.term.borrow().frames.len(), 1);
    assert!(w.state().is_dir());
}

#[test]
fn run_opens_with_the_tty_facts_and_environment() {
    let w = World::new();
    let seen = RefCell::new(None);
    let open = |a: &OpenArgs| -> io::Result<Box<dyn Terminal>> {
        *seen.borrow_mut() = Some((a.own_uid, a.stdin_tty, a.stdout_tty, a.env.len()));
        Err(io::Error::other("stop"))
    };
    run_with(w.env(), w.uid, &mut io::empty(), true, &open, &[]);
    assert_eq!(*seen.borrow(), Some((w.uid, true, true, 3)));
}

#[test]
fn run_reports_an_open_failure_on_stderr_only() {
    let w = World::new();
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Err(io::Error::other("no tty")) };
    let done = run_with(w.env(), w.uid, &mut io::empty(), true, &open, &[]);
    assert_eq!(done.code, 1);
    assert_eq!(done.out, "");
    assert!(done.err.contains("no tty"), "{}", done.err);
}

#[test]
fn run_without_home_fails_before_opening() {
    let done = run_with(
        BTreeMap::new(),
        1,
        &mut io::empty(),
        true,
        &no_terminal,
        &[],
    );
    assert_eq!(done.code, 1);
    assert!(done.err.contains("HOME"), "{}", done.err);
    assert_eq!(done.out, "");
}

#[test]
fn run_refuses_a_state_directory_others_can_write() {
    let w = World::new();
    fs::create_dir_all(w.state()).unwrap();
    fs::set_permissions(w.state(), fs::Permissions::from_mode(0o777)).unwrap();
    let done = run_with(w.env(), w.uid, &mut io::empty(), true, &no_terminal, &[]);
    assert_eq!(done.code, 1);
    assert!(done.err.contains("state directory"), "{}", done.err);
}

#[test]
fn run_ended_by_a_signal_ends_as_that_signal_after_restoring() {
    for signo in [1, 3, 15] {
        let w = World::new();
        let shared = script(vec![]);
        shared.term.borrow_mut().signalled = Some(signo);
        let done = run_on_terminal(&w, &shared);
        assert_eq!(done.ended, Some(signo));
        assert_eq!(i32::from(done.code), 128 + signo);
        assert_eq!(done.err, "");
        assert_eq!(shared.log.borrow()[0], "terminal restored");
    }
}

#[test]
fn run_takes_over_a_stale_run_record_and_removes_it_before_ending() {
    for signo in [None, Some(15)] {
        let w = World::new();
        ensure_private_dir(&w.state(), w.uid).unwrap();
        let record = w.state().join("keeper-run.json");
        fs::write(&record, r#"{"pid":99999,"start_s":1,"written_ms":1}"#).unwrap();
        let shared = script(quit_after_one_tick());
        shared.term.borrow_mut().signalled = signo;
        let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(shared.clone())) };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let left_at_signal = Cell::new(None);
        let mut ctx = Ctx {
            env: w.env(),
            stdin: &mut io::empty(),
            stdout: &mut out,
            stderr: &mut err,
            now_ms: &|| 1_700_000_000_000,
            exe: PathBuf::new(),
            uid: w.uid,
            stdin_tty: true,
            stdout_tty: true,
            proc_exists: false,
            open: &open,
            end_by_signal: &|_| left_at_signal.set(Some(record.exists())),
        };
        run_args(&[], &mut ctx);
        assert!(!record.exists(), "{signo:?}");
        assert_eq!(left_at_signal.get(), signo.map(|_| false));
    }
}

const STALE: &str = r#"{"pid":99999,"start_s":1,"written_ms":1}"#;

/// A `ps` that notes each call in `calls`, then runs `body` with `$d` the world's directory.
fn stand_in_ps(w: &World, body: &str) -> BTreeMap<String, String> {
    let d = w.dir.path().display();
    let script = format!("#!/bin/sh\nd='{d}'\necho \"$@\" >> \"$d/calls\"\n{body}\n");
    let ps = w.dir.write("bin/ps", &script);
    fs::set_permissions(&ps, fs::Permissions::from_mode(0o755)).unwrap();
    let mut env = w.env();
    env.insert("PATH".to_string(), format!("{d}/bin"));
    env
}

#[test]
fn the_first_frame_does_not_wait_for_ps_which_is_asked_once() {
    let w = World::new();
    // Answers only once a frame is on screen: a probe made before it runs into its deadline.
    // The deadline is short, so it also notes being asked before the last of the keeper's
    // files was there: writing them waits for the disk.
    let env = stand_in_ps(
        &w,
        r#"[ -e "$d/.config/ccworld/keeper/.claude/skills/relay/SKILL.md" ] || : > "$d/early"
while [ ! -e "$d/frame" ]; do /bin/sleep 0.01; done
echo "${4%%,*} 00:05""#,
    );
    ensure_private_dir(&w.state(), w.uid).unwrap();
    let record = w.state().join("keeper-run.json");
    fs::write(&record, STALE).unwrap();
    let mut shared = script(quit_after_one_tick());
    shared.shown = Some(w.dir.path().join("frame"));
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(shared.clone())) };
    run_with(env, w.uid, &mut io::empty(), true, &open, &[]);
    // Taken over and then removed on the way out, so `ps` did answer: after the frame.
    assert!(!record.exists());
    let calls = crate::sys::read_capped(&w.dir.path().join("calls"), 4096);
    let want = format!("-o pid=,etime= -p {},99999\n", std::process::id());
    assert_eq!(calls.unwrap().unwrap(), want);
    assert!(!w.dir.path().join("early").exists());
}

#[test]
fn a_failed_or_slow_probe_leaves_an_existing_record_alone() {
    for body in ["exit 1", "exec /bin/sleep 5"] {
        let w = World::new();
        let env = stand_in_ps(&w, body);
        ensure_private_dir(&w.state(), w.uid).unwrap();
        let record = w.state().join("keeper-run.json");
        fs::write(&record, STALE).unwrap();
        let shared = script(quit_after_one_tick());
        let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(shared.clone())) };
        run_with(env, w.uid, &mut io::empty(), true, &open, &[]);
        let left = crate::sys::read_capped(&record, 4096).unwrap();
        assert_eq!(left.as_deref(), Some(STALE), "{body}");
    }
}

#[test]
fn run_not_ended_by_a_signal_does_not_end_the_process() {
    let w = World::new();
    let done = run_on_terminal(&w, &script(quit_after_one_tick()));
    assert_eq!((done.code, done.ended), (0, None));
}

#[test]
fn run_drops_the_terminal_before_writing_an_error() {
    let w = World::new();
    let shared = script(vec![vec![]]);
    shared.term.borrow_mut().remote = Some("break".to_string());
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(shared.clone())) };
    let mut err = Logged(shared.log.clone(), Vec::new());
    let mut out = Vec::new();
    let clock = || 1_700_000_000_000;
    let mut ctx = Ctx {
        env: w.env(),
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid: w.uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
        end_by_signal: &|_| {},
    };
    let code = run_args(&[], &mut ctx);
    assert_eq!(code, 1);
    assert!(String::from_utf8(err.1).unwrap().contains("screen gone"));
    // `writeln!` writes the message and the newline separately.
    assert_eq!(
        shared.log.borrow()[..2],
        ["terminal restored", "stderr written"]
    );
}

mod cli_errors;
mod demo;
mod keeper;
mod keeper_command;
mod liveness;
mod profile_report;
mod subcommands;
mod telemetry;
mod tokens;
mod tokens_detail;
mod tokens_spend;

#[test]
fn run_with_only_one_stream_a_terminal_prints_usage_and_does_not_open() {
    for (stdin_tty, stdout_tty) in [(true, false), (false, true)] {
        let w = World::new();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let clock = || 1;
        let mut ctx = Ctx {
            env: w.env(),
            stdin: &mut io::empty(),
            stdout: &mut out,
            stderr: &mut err,
            now_ms: &clock,
            exe: PathBuf::new(),
            uid: w.uid,
            stdin_tty,
            stdout_tty,
            proc_exists: false,
            open: &no_terminal,
            end_by_signal: &|_| {},
        };
        assert_eq!(run_args(&[], &mut ctx), 0);
        assert!(String::from_utf8(out).unwrap().contains(USAGE));
        assert_eq!(err, b"");
    }
}

#[test]
fn run_clears_the_approval_saved_for_the_keepers_directory_if_it_exists() {
    let allow = r#"{"permissions":{"allow":["SendMessage"]}}"#;
    // The built-in directory, one named in the settings file, and one that is not there.
    let cases = [
        (None, ".config/ccworld/keeper", true),
        (Some("work"), "work", true),
        (Some("work/gone"), "work", false),
    ];
    for (named, root, cleared) in cases {
        let w = World::new();
        // Each is its own repository, so no rule file outside the test is looked at.
        w.dir.write(&format!("{root}/.git/HEAD"), "");
        let rules = format!("{root}/.claude/settings.local.json");
        let rules = w.dir.write(&rules, allow);
        if let Some(named) = named {
            let dir = w.dir.path().join(named);
            let prefs = format!(r#"{{"keeper":{{"dir":"{}"}}}}"#, dir.display());
            w.dir.write(".config/ccworld/settings.json", &prefs);
        }
        run_on_terminal(&w, &script(quit_after_one_tick()));
        let left = crate::sys::read_capped(&rules, 4096).unwrap().unwrap();
        assert_eq!(!left.contains("SendMessage"), cleared, "{named:?}");
    }
}

#[test]
fn commands_that_print_and_exit_write_no_window_mark() {
    let w = World::new();
    for args in [&["tokens"][..], &["usage"], &["bench", "--frames", "1"]] {
        let done = run(&w, "", args);
        let all = format!("{}{}", done.out, done.err);
        // `bench` prints its own frame measurements, which may hold other escapes.
        assert!(!all.contains("\u{1b}]1337"), "{args:?}: {all:?}");
        assert!(!all.contains("SetUserVar"), "{args:?}: {all:?}");
    }
}
