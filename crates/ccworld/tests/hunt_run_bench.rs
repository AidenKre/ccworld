//! Adversarial tests of `ccworld run` (spec R1) over a scripted terminal, and of `ccworld
//! bench` (spec R5) through the binary: window sizes at the edges, a panicking terminal, keys
//! that end the run, and bench reports for the smallest runs.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ccworld::build::BUILD;
use ccworld::commands::{Ctx, run_args};
use ccworld_term::graphics::QUERY;
use ccworld_term::kitty::{Incoming, Kitty, Parts};
use ccworld_term::textsize::PROBE;
use ccworld_term::tty::{ENTER, LEAVE, MARK, Runner, UNMARK};
use ccworld_term::{Caps, Frame, Input, Key, Notification, OpenArgs, Terminal};

/// A scratch directory, removed on drop.
struct TempDir(PathBuf);

#[cfg(test)]
impl TempDir {
    fn new(tag: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("ccw-hunt-rb-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// What the scripted terminal saw, shared with the test after the run drops it.
#[derive(Default)]
struct Seen {
    frames: Vec<(u16, u16)>,
    restored: bool,
}

/// A terminal that reports `size`, hands out `inputs` one batch per poll and, if `panic_at`
/// is reached, panics while presenting that frame.
struct Script {
    size: (u16, u16),
    inputs: VecDeque<Vec<Input>>,
    panic_at: Option<usize>,
    seen: Rc<RefCell<Seen>>,
    /// Whatever must be dropped together with the terminal, such as a real one.
    held: Option<Box<dyn std::any::Any>>,
}

#[cfg(test)]
impl Terminal for Script {
    fn size(&self) -> (u16, u16) {
        self.size
    }
    fn caps(&self) -> Caps {
        Caps::default()
    }
    fn poll_input(&mut self, _: Duration) -> Vec<Input> {
        let batch = self
            .inputs
            .pop_front()
            .unwrap_or_else(|| vec![Input::Key(Key::Char('q'))]);
        for input in &batch {
            if let Input::Resize { cols, rows } = input {
                self.size = (*cols, *rows);
            }
        }
        batch
    }
    fn present(&mut self, f: &Frame) -> io::Result<()> {
        let mut seen = self.seen.borrow_mut();
        if self.panic_at == Some(seen.frames.len()) {
            drop(seen);
            panic!("terminal broke mid-frame");
        }
        seen.frames.push((f.cols(), f.rows()));
        Ok(())
    }
    fn notify(&mut self, _: &Notification) -> io::Result<()> {
        Ok(())
    }
    fn focus_session(&mut self, _: u32) {}
    fn request_focused(&mut self, _: &[u32]) {}
    fn remote_status(&self) -> Option<String> {
        None
    }
    fn signalled(&self) -> Option<i32> {
        None
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        self.seen.borrow_mut().restored = true;
    }
}

/// Runs `args` with `env`, both streams terminals or neither, opening `script` if asked.
#[cfg(test)]
fn run_with(
    env: BTreeMap<String, String>,
    ttys: bool,
    script: Option<Script>,
    args: &[&str],
) -> (u8, String, String, bool) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let tick = std::cell::Cell::new(1_700_000_000_000_u64);
    // Each reading is a quarter second later, so every poll can start a new frame.
    let clock = || {
        tick.set(tick.get() + 250);
        tick.get()
    };
    let script = RefCell::new(script);
    let opened = RefCell::new(false);
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> {
        *opened.borrow_mut() = true;
        match script.borrow_mut().take() {
            Some(s) => Ok(Box::new(s)),
            None => Err(io::Error::other("no terminal")),
        }
    };
    let uid = env
        .get("HOME")
        .and_then(|h| fs::metadata(h).ok())
        .map_or(u32::MAX, |m| m.uid());
    let mut ctx = Ctx {
        env,
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::from("/opt/tools/ccworld"),
        uid,
        stdin_tty: ttys,
        stdout_tty: ttys,
        proc_exists: false,
        open: &open,
        end_by_signal: &|_| {},
    };
    let words: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let code = run_args(&words, &mut ctx);
    let opened = *opened.borrow();
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
        opened,
    )
}

fn home_env(home: &Path) -> BTreeMap<String, String> {
    BTreeMap::from([("HOME".to_string(), home.display().to_string())])
}

fn script(size: (u16, u16), inputs: Vec<Vec<Input>>) -> (Script, Rc<RefCell<Seen>>) {
    let seen = Rc::new(RefCell::new(Seen::default()));
    let s = Script {
        size,
        inputs: inputs.into(),
        panic_at: None,
        seen: seen.clone(),
        held: None,
    };
    (s, seen)
}

fn usage_text() -> String {
    let v = format!("ccworld {} ({BUILD})", env!("CARGO_PKG_VERSION"));
    format!("{v}\n{}\n", ccworld::cli::USAGE)
}

#[test]
fn without_terminals_both_forms_print_exactly_version_and_usage_and_touch_nothing() {
    let dir = TempDir::new("notty");
    let state = dir.0.join("state-must-not-appear");
    let mut env = home_env(&dir.0);
    env.insert("CCWORLD_STATE_DIR".into(), state.display().to_string());
    for args in [&[][..], &["run"]] {
        let (code, out, err, opened) = run_with(env.clone(), false, None, args);
        assert_eq!((code, err.as_str(), opened), (0, "", false), "{args:?}");
        assert_eq!(out, usage_text(), "{args:?}");
    }
    assert!(!state.exists());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn without_terminals_usage_wins_over_a_missing_home_and_a_hostile_state_dir() {
    let dir = TempDir::new("nohome");
    let open_dir = dir.0.join("open");
    fs::create_dir(&open_dir).unwrap();
    fs::set_permissions(&open_dir, fs::Permissions::from_mode(0o777)).unwrap();
    for env in [
        BTreeMap::new(),
        BTreeMap::from([("HOME".to_string(), "relative/home".to_string())]),
        BTreeMap::from([
            ("HOME".to_string(), dir.0.display().to_string()),
            (
                "CCWORLD_STATE_DIR".to_string(),
                open_dir.display().to_string(),
            ),
        ]),
    ] {
        let (code, out, err, _) = run_with(env.clone(), false, None, &[]);
        assert_eq!(
            (code, out, err),
            (0, usage_text(), String::new()),
            "{env:?}"
        );
    }
}

/// The output of a real terminal, kept after the terminal is dropped.
#[derive(Clone, Default)]
struct Out(Arc<Mutex<Vec<u8>>>);

#[cfg(test)]
impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An `stty` that answers `-g` with `SAVED` and logs every call.
#[derive(Clone, Default)]
struct Stty(Arc<Mutex<Vec<String>>>);

const SAVED: &str = "500:5:bf:8a3b";

#[cfg(test)]
impl Runner for Stty {
    fn run(&self, args: &[&str]) -> io::Result<String> {
        let call = args.join(" ");
        self.0.lock().unwrap().push(call.clone());
        Ok(match call.as_str() {
            "-g" => format!("{SAVED}\n"),
            "size" => "24 80\n".to_string(),
            _ => String::new(),
        })
    }
}

/// The real terminal, started on fakes that record what it writes and runs.
#[cfg(test)]
fn real_terminal(out: &Out, stty: &Stty) -> (Kitty, Sender<Incoming>) {
    let (tx, incoming) = mpsc::channel();
    let parts = Parts {
        out: Box::new(out.clone()),
        incoming,
        runner: Box::new(stty.clone()),
        probe_timeout: Duration::from_millis(30),
        signalled: Arc::default(),
    };
    (Kitty::start(parts).unwrap(), tx)
}

#[test]
fn a_panic_inside_the_terminal_still_gives_the_terminal_back() {
    let dir = TempDir::new("panic");
    let (out, stty) = (Out::default(), Stty::default());
    let (mut s, seen) = script((80, 24), vec![vec![], vec![], vec![]]);
    s.panic_at = Some(1);
    // The real terminal rides along, so that what puts the screen back is its own drop.
    s.held = Some(Box::new(real_terminal(&out, &stty)));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    // Whether the run lets the panic out or turns it into an exit code is not the point.
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_with(home_env(&dir.0), true, Some(s), &[])
    }));
    std::panic::set_hook(previous);
    drop(caught);
    let screen = [ENTER, MARK, QUERY, PROBE, LEAVE, UNMARK].concat();
    assert_eq!(*out.0.lock().unwrap(), screen);
    assert_eq!(
        *stty.0.lock().unwrap(),
        ["-g", "raw -echo", "size", SAVED],
        "the saved mode was not put back"
    );
    let seen = seen.borrow();
    assert!(seen.restored, "terminal not dropped after the panic");
    assert_eq!(seen.frames.len(), 1);
}

#[test]
fn no_build_profile_turns_a_panic_into_an_abort() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let manifest = fs::read_to_string(root).unwrap();
    for line in manifest.lines() {
        let line: String = line.split('#').next().unwrap().split_whitespace().collect();
        assert!(
            !(line.starts_with("panic=") && line.contains("abort")),
            "the terminal would stay broken after a panic: {line}"
        );
    }
}

#[test]
fn ctrl_c_ends_the_run_like_q_with_status_0() {
    for key in [Key::CtrlC, Key::Char('q')] {
        let dir = TempDir::new("keys");
        let (s, seen) = script((80, 24), vec![vec![], vec![Input::Key(key)]]);
        let (code, out, err, opened) = run_with(home_env(&dir.0), true, Some(s), &["run"]);
        assert_eq!(
            (code, out.as_str(), err.as_str(), opened),
            (0, "", "", true),
            "{key:?}"
        );
        let seen = seen.borrow();
        assert!(seen.restored, "{key:?}");
        assert_eq!(seen.frames.len(), 1, "{key:?}");
    }
}

#[test]
fn windows_from_empty_to_very_large_run_and_quit_cleanly() {
    for size in [
        (0, 0),
        (1, 1),
        (0, 40),
        (120, 0),
        (1, 300),
        (400, 1),
        (3, 2),
        (1000, 400),
    ] {
        let dir = TempDir::new("sizes");
        let (s, seen) = script(size, vec![vec![], vec![], vec![Input::Key(Key::Char('q'))]]);
        let (code, _, err, _) = run_with(home_env(&dir.0), true, Some(s), &[]);
        assert_eq!((code, err.as_str()), (0, ""), "{size:?}");
        let seen = seen.borrow();
        assert!(seen.restored, "{size:?}");
        // A window with no cells still gets its frames, of that size.
        assert!(!seen.frames.is_empty(), "{size:?}: nothing was drawn");
        assert!(
            seen.frames.iter().all(|f| *f == size),
            "{size:?}: {:?}",
            seen.frames
        );
    }
}

#[test]
fn resizes_to_nothing_and_back_between_frames_do_not_end_the_run() {
    let dir = TempDir::new("resize");
    let resize = |cols, rows| vec![Input::Resize { cols, rows }];
    let inputs = vec![
        vec![],
        resize(0, 0),
        resize(1, 1),
        resize(500, 200),
        resize(2, 0),
        resize(80, 24),
        vec![Input::Key(Key::Char('q'))],
    ];
    let (s, seen) = script((80, 24), inputs);
    let (code, _, err, _) = run_with(home_env(&dir.0), true, Some(s), &[]);
    assert_eq!((code, err.as_str()), (0, ""));
    let seen = seen.borrow();
    assert!(seen.restored);
    // One frame per poll, each at the size the window had then, empty ones included.
    assert_eq!(
        seen.frames,
        [(80, 24), (0, 0), (1, 1), (500, 200), (2, 0), (80, 24)]
    );
}

/// The binary with HOME and TMPDIR at `dir` and only PATH and the coverage variables kept.
#[cfg(test)]
fn bench(dir: &Path, args: &[&str]) -> std::process::Output {
    bench_with_tmp(dir, dir, args)
}

/// As `bench`, with TMPDIR at `tmp`.
#[cfg(test)]
fn bench_with_tmp(dir: &Path, tmp: &Path, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ccworld"));
    cmd.env_clear()
        .arg("bench")
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .env("TMPDIR", tmp)
        .stdin(Stdio::null());
    for (key, value) in std::env::vars() {
        let coverage = key == "LLVM_PROFILE_FILE" || key.starts_with("CARGO_LLVM_COV");
        if key == "PATH" || coverage {
            cmd.env(key, value);
        }
    }
    cmd.output().unwrap()
}

/// The numbers after `label` in `line`, split on `/`.
#[cfg(test)]
fn numbers_after(line: &str, label: &str) -> Vec<u64> {
    let (_, rest) = line
        .split_once(label)
        .unwrap_or_else(|| panic!("{label} in {line}"));
    let field = rest.split_whitespace().next().unwrap();
    field.split('/').map(|n| n.parse().unwrap()).collect()
}

#[test]
fn a_one_frame_bench_reports_one_sample_so_every_rank_equals_the_mean() {
    let dir = TempDir::new("bench1");
    let out = bench(&dir.0, &["--frames", "1"]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    let text = String::from_utf8(out.stdout).unwrap();
    let first = text.lines().next().unwrap();
    assert!(first.starts_with("frames 1 "), "{first}");
    let us = numbers_after(first, "frame µs ");
    let cells = numbers_after(first, "changed cells ");
    let bytes = numbers_after(first, "bytes ");
    assert_eq!(us.len(), 2);
    assert_eq!(us[0], us[1], "{first}");
    assert_eq!(cells[0], cells[1], "{first}");
    assert_eq!((bytes[0], bytes[0]), (bytes[1], bytes[2]), "{first}");
    assert!(numbers_after(first, "json 4MiB µs ")[0] > 0, "{first}");
    assert!(numbers_after(first, "json 10k µs ")[0] > 0, "{first}");
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn bench_ranks_are_ordered_and_changed_cells_fit_the_screen() {
    let dir = TempDir::new("bench37");
    let out = bench(&dir.0, &["--frames", "37"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    let recorded = |l: &&str| l.starts_with("frames 37 ") || l.starts_with("full · frames 37 ");
    for line in text.lines().filter(recorded) {
        let us = numbers_after(line, "frame µs ");
        let cells = numbers_after(line, "changed cells ");
        let bytes = numbers_after(line, "bytes ");
        assert!(us[0] <= us[1], "{line}");
        assert!(cells[0] <= cells[1] && cells[1] <= 272 * 80, "{line}");
        assert!(bytes[0] <= bytes[2] && bytes[1] <= bytes[2], "{line}");
    }
    assert_eq!(text.lines().filter(recorded).count(), 2, "{text}");
}

#[test]
fn bench_refuses_out_of_range_counts_without_measuring() {
    let dir = TempDir::new("benchbad");
    for args in [
        &["--frames", "0"][..],
        &["--frames", "10001"],
        &["--frames", "4294967296"],
        &["--frames", " 5"],
        &["--frames", "٣"],
        &["--live", "0"],
        &["--live", "3601"],
        &["--live", "1.5"],
        &["--frames"],
        &["--frames", "5", "--live"],
    ] {
        let out = bench(&dir.0, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(!out.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn a_live_bench_whose_temp_dir_is_a_file_fails_after_the_frame_report() {
    let dir = TempDir::new("benchtmp");
    let blocker = dir.0.join("blocker");
    fs::write(&blocker, b"x").unwrap();
    let out = bench_with_tmp(&dir.0, &blocker, &["--frames", "1", "--live", "1"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .starts_with("frames 1 ")
    );
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("live bench failed")
    );
    assert_eq!(fs::read(&blocker).unwrap(), b"x");
}
