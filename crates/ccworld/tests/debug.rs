//! The debug log as a whole run uses it: flags and the variable, the lines `run_fleet` writes,
//! what a signal or a failure does to them, and the commands that must never start one.
//! In-process over a fake terminal; the log and the panic hook are process-wide, so the tests
//! take turns.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ccworld::commands::{Ctx, run_args};
use ccworld::debug::{self, Level, Settings, field, redact};
use ccworld_term::{Caps, Frame, Input, Key, Notification, Terminal};

static TURN: Mutex<()> = Mutex::new(());

/// Takes the turn; a test that failed while holding it does not stop the others.
fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A scratch home directory, removed on drop.
struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> io::Result<Home> {
        let dir = std::env::temp_dir().join(format!("ccw-dbg-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir)?;
        Ok(Home(dir))
    }

    fn state(&self) -> PathBuf {
        self.0.join(".local/state/ccworld")
    }

    fn debug_dir(&self) -> PathBuf {
        self.state().join("debug")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// A terminal that asks to quit at once, or reports a signal.
struct Scripted {
    signal: Option<i32>,
}

impl Terminal for Scripted {
    fn size(&self) -> (u16, u16) {
        (136, 40)
    }
    fn caps(&self) -> Caps {
        Caps::default()
    }
    fn poll_input(&mut self, _: Duration) -> Vec<Input> {
        match self.signal {
            Some(_) => Vec::new(),
            None => vec![Input::Key(Key::Char('q'))],
        }
    }
    fn present(&mut self, _: &Frame) -> io::Result<()> {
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
        self.signal
    }
}

/// What a run gave back.
struct Done {
    code: u8,
    stderr: String,
    opened: bool,
}

/// Runs `ccworld args` in `home` with `extra` added to a bare environment. `on_signal` stands
/// for the call that ends the process.
fn run(
    home: &Home,
    extra: &[(&str, &str)],
    args: &[&str],
    signal: Option<i32>,
) -> io::Result<Done> {
    run_with(home, extra, args, signal, &|_| {})
}

fn run_with(
    home: &Home,
    extra: &[(&str, &str)],
    args: &[&str],
    signal: Option<i32>,
    on_signal: &dyn Fn(i32),
) -> io::Result<Done> {
    let mut env = BTreeMap::from([("HOME".to_string(), home.0.display().to_string())]);
    env.extend(
        extra
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string())),
    );
    let uid = fs::metadata(&home.0)?.uid();
    let opened = AtomicBool::new(false);
    let open = |_: &ccworld_term::OpenArgs| -> io::Result<Box<dyn Terminal>> {
        opened.store(true, Ordering::SeqCst);
        Ok(Box::new(Scripted { signal }))
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = || 1_700_000_000_000;
    let mut ctx = Ctx {
        env,
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
        end_by_signal: on_signal,
    };
    let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let code = run_args(&args, &mut ctx);
    // The panic hook a debug run installs stays in the process; put the default back.
    drop(std::panic::take_hook());
    Ok(Done {
        code,
        stderr: String::from_utf8_lossy(&err).into_owned(),
        opened: opened.load(Ordering::SeqCst),
    })
}

/// Every line of every log file in `dir`, oldest first.
fn log_lines(dir: &Path) -> io::Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        files.push(entry?.path());
    }
    files.sort();
    let mut lines = Vec::new();
    for file in files {
        lines.extend(fs::read_to_string(file)?.lines().map(str::to_string));
    }
    Ok(lines)
}

/// Runs a command that prints, and returns what it printed.
fn run_for_output(home: &Home, args: &[&str]) -> io::Result<String> {
    let env = BTreeMap::from([("HOME".to_string(), home.0.display().to_string())]);
    let uid = fs::metadata(&home.0)?.uid();
    let open = |_: &ccworld_term::OpenArgs| -> io::Result<Box<dyn Terminal>> {
        Err(io::Error::other("not wanted"))
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = Ctx {
        env,
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &|| 0,
        exe: PathBuf::new(),
        uid,
        stdin_tty: false,
        stdout_tty: false,
        proc_exists: false,
        open: &open,
        end_by_signal: &|_| {},
    };
    let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    assert_eq!(
        run_args(&args, &mut ctx),
        0,
        "{}",
        String::from_utf8_lossy(&err)
    );
    Ok(String::from_utf8_lossy(&out).into_owned())
}

#[test]
fn the_flag_gives_a_startup_line_and_a_quit_line_and_nothing_private() {
    let _turn = turn();
    let home = Home::new("flag").unwrap();
    let done = run(&home, &[], &["--debug"], None).unwrap();
    assert_eq!(done.code, 0, "{}", done.stderr);
    let lines = log_lines(&home.debug_dir()).unwrap();
    assert_eq!(lines.len(), 2, "{lines:?}");
    let (first, last) = (&lines[0], &lines[1]);
    assert!(first.starts_with(r#"{"t_ms":"#), "{first}");
    assert!(
        first.contains(r#""level":"info","area":"app","event":"startup""#),
        "{first}"
    );
    assert!(
        first.contains(&format!(r#""version":"{}""#, env!("CARGO_PKG_VERSION"))),
        "{first}"
    );
    assert!(first.contains(r#""cols":136,"rows":40"#), "{first}");
    assert!(
        first.contains(r#""state_dir":"~/.local/state/ccworld""#),
        "{first}"
    );
    assert!(first.contains(r#""level":"info","cols""#), "{first}");
    assert!(
        last.contains(r#""event":"quit","fields":{"reason":"quit key"}"#),
        "{last}"
    );
    let home_text = home.0.display().to_string();
    assert!(lines.iter().all(|l| !l.contains(&home_text)), "{lines:?}");
    let mode = fs::metadata(home.debug_dir()).unwrap().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(!debug::enabled(Level::Error), "the log ended with the run");
}

#[test]
fn run_takes_the_flag_too_and_the_variable_asks_for_a_log_without_it() {
    let _turn = turn();
    for (tag, extra, args) in [
        ("run", vec![], vec!["run", "--debug"]),
        ("one", vec![("CCWORLD_DEBUG", "1")], vec![]),
        ("trace", vec![("CCWORLD_DEBUG", "trace")], vec!["run"]),
    ] {
        let home = Home::new(tag).unwrap();
        let done = run(&home, &extra, &args, None).unwrap();
        assert_eq!(done.code, 0, "{tag}: {}", done.stderr);
        let lines = log_lines(&home.debug_dir()).unwrap();
        // At trace the quit key itself is a line, between startup and quit.
        let key =
            r#""level":"trace","area":"keys","event":"key","fields":{"key":"q","mode":"fleet"}"#;
        let want = if tag == "trace" { 3 } else { 2 };
        assert_eq!(lines.len(), want, "{tag}: {lines:?}");
        assert_eq!(
            lines.iter().any(|l| l.contains(key)),
            tag == "trace",
            "{tag}"
        );
        let level = if tag == "trace" {
            r#""level":"trace""#
        } else {
            r#""level":"info""#
        };
        assert!(
            lines[0].contains(&format!("{level},\"cols\"")),
            "{tag}: {}",
            lines[0]
        );
    }
}

#[test]
fn without_the_flag_or_with_a_variable_that_means_off_nothing_is_made() {
    let _turn = turn();
    for (tag, extra) in [
        ("none", vec![]),
        ("zero", vec![("CCWORLD_DEBUG", "0")]),
        ("empty", vec![("CCWORLD_DEBUG", "")]),
        ("word", vec![("CCWORLD_DEBUG", "yes")]),
    ] {
        let home = Home::new(tag).unwrap();
        let done = run(&home, &extra, &[], None).unwrap();
        assert_eq!((done.code, done.opened), (0, true), "{tag}");
        assert!(
            home.state().is_dir(),
            "{tag}: the run itself uses the state directory"
        );
        assert!(!home.debug_dir().exists(), "{tag}");
    }
}

#[test]
fn the_quit_line_is_on_the_disk_before_a_signal_ends_the_process() {
    let _turn = turn();
    let home = Home::new("signal").unwrap();
    let seen = Mutex::new(Vec::new());
    let dir = home.debug_dir();
    let done = run_with(&home, &[], &["--debug"], Some(15), &|signo| {
        seen.lock().unwrap().push((signo, log_lines(&dir).unwrap()));
    })
    .unwrap();
    assert_eq!(done.code, 143);
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.len(), 1);
    let (signo, lines) = &seen[0];
    assert_eq!(*signo, 15);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[1].contains(r#""reason":"signal 15""#), "{lines:?}");
}

#[test]
fn a_terminal_that_will_not_open_is_logged_as_the_reason_for_quitting() {
    let _turn = turn();
    let home = Home::new("noopen").unwrap();
    let mut env = BTreeMap::from([("HOME".to_string(), home.0.display().to_string())]);
    env.insert("CCWORLD_DEBUG".to_string(), "1".to_string());
    let uid = fs::metadata(&home.0).unwrap().uid();
    let open = |_: &ccworld_term::OpenArgs| -> io::Result<Box<dyn Terminal>> {
        Err(io::Error::other("no terminal here"))
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = Ctx {
        env,
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &|| 1_700_000_000_000,
        exe: PathBuf::new(),
        uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
        end_by_signal: &|_| {},
    };
    assert_eq!(run_args(&[], &mut ctx), 1);
    let lines = log_lines(&home.debug_dir()).unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("the terminal could not be opened"),
        "{lines:?}"
    );
    assert!(String::from_utf8(err).unwrap().contains("no terminal here"));
}

#[test]
fn a_log_that_cannot_start_stops_the_run_before_the_terminal_is_touched() {
    let _turn = turn();
    let home = Home::new("blocked").unwrap();
    fs::create_dir_all(home.state()).unwrap();
    fs::set_permissions(
        home.state(),
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .unwrap();
    fs::write(home.debug_dir(), "a file where the directory belongs").unwrap();
    let done = run(&home, &[], &["--debug"], None).unwrap();
    assert_eq!(done.code, 1);
    assert!(!done.opened);
    assert!(
        done.stderr.contains("the debug log cannot be started"),
        "{}",
        done.stderr
    );
}

#[test]
fn the_hook_and_the_status_line_never_start_a_log_whatever_the_variable_says() {
    let _turn = turn();
    let home = Home::new("quiet").unwrap();
    let env = [("CCWORLD_DEBUG", "trace")];
    assert_eq!(run(&home, &env, &["hook"], None).unwrap().code, 0);
    assert_eq!(run(&home, &env, &["statusline"], None).unwrap().code, 0);
    assert_eq!(
        run(&home, &env, &["keeper-hook", "status"], None)
            .unwrap()
            .code,
        0
    );
    assert_eq!(
        run(&home, &env, &["status", "--json"], None).unwrap().code,
        0
    );
    assert!(!home.debug_dir().exists());
    assert!(!debug::enabled(Level::Error));
}

#[test]
fn debug_path_and_tail_read_back_what_a_run_wrote() {
    let _turn = turn();
    let home = Home::new("read").unwrap();
    let empty = run_for_output(&home, &["debug", "path"]).unwrap();
    assert!(empty.contains("newest: none yet"), "{empty}");
    let none = run_for_output(&home, &["debug", "tail"]).unwrap();
    assert!(none.contains("no debug log yet"), "{none}");
    run(&home, &[], &["--debug"], None).unwrap();
    let path = run_for_output(&home, &["debug", "path"]).unwrap();
    assert!(
        path.contains(&format!("directory: {}", home.debug_dir().display())),
        "{path}"
    );
    assert!(path.contains("ccworld-1700000000-000000.jsonl"), "{path}");
    let tail = run_for_output(&home, &["debug", "tail", "1"]).unwrap();
    assert_eq!(tail.lines().count(), 1, "{tail}");
    assert!(
        tail.contains("INFO") && tail.contains("quit  reason=quit key"),
        "{tail}"
    );
    let both = run_for_output(&home, &["debug", "tail"]).unwrap();
    assert_eq!(both.lines().count(), 2, "{both}");
    assert!(both.contains("startup  version="), "{both}");
}

#[test]
fn an_event_from_anywhere_reaches_the_running_log_and_a_prompt_never_does() {
    let _turn = turn();
    let home = Home::new("global").unwrap();
    fs::create_dir_all(home.debug_dir()).unwrap();
    let fake_home = "/work/ada";
    let prompt = "please delete the production database";
    let settings = Settings::new(home.debug_dir(), Level::Info, 5, fake_home.to_string());
    let guard = debug::start(Some(settings)).unwrap().unwrap();
    assert!(debug::enabled(Level::Info));
    assert!(!debug::enabled(Level::Debug));
    debug::log(Level::Info, "keys", "typed", || {
        vec![
            field("session", redact::short_id("0123456789abcdef-hidden")),
            field("file", redact::file_id("/work/ada/proj/plan.jsonl")),
            field(
                "path",
                redact::tilde("/work/ada/proj/plan.jsonl", fake_home),
            ),
            field("text", redact::length_only(prompt)),
            field("careless", "opened /work/ada/proj/plan.jsonl"),
        ]
    });
    debug::log(Level::Debug, "keys", "too noisy", || {
        panic!("built for nothing")
    });
    drop(guard);
    assert!(!debug::enabled(Level::Error));
    let lines = log_lines(&home.debug_dir()).unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert!(line.contains(r#""session":"01234567""#), "{line}");
    assert!(line.contains(r#""path":"~/proj/plan.jsonl""#), "{line}");
    assert!(line.contains(r#""text":"<37 chars>""#), "{line}");
    assert!(
        line.contains(r#""careless":"opened ~/proj/plan.jsonl""#),
        "{line}"
    );
    for private in [fake_home, "production", "database", "hidden", "89abcdef"] {
        assert!(!line.contains(private), "{private}: {line}");
    }
}
