//! Runs the built binary with a cleared environment: the subcommands the first build ships.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A scratch directory, removed on drop (`testutil` is not reachable from `tests/`).
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> std::io::Result<TempDir> {
        let dir = std::env::temp_dir().join(format!("ccw-cmd-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir)?;
        Ok(TempDir(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The binary with only PATH and the coverage variables set.
fn ccworld(cwd: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ccworld"));
    cmd.env_clear().args(args).current_dir(cwd);
    for (key, value) in std::env::vars() {
        let coverage = key == "LLVM_PROFILE_FILE" || key.starts_with("CARGO_LLVM_COV");
        if key == "PATH" || coverage {
            cmd.env(key, value);
        }
    }
    cmd.stdin(Stdio::null());
    cmd
}

fn run(cmd: &mut Command) -> std::io::Result<Output> {
    cmd.output()
}

#[test]
fn version_flag_prints_the_version() {
    let dir = TempDir::new("version").unwrap();
    let out = run(&mut ccworld(&dir.0, &["--version"])).unwrap();
    assert!(out.status.success());
    let want = format!("ccworld {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), want);
}

#[test]
fn hook_with_no_home_exits_0_with_empty_stdout() {
    let dir = TempDir::new("hook").unwrap();
    let out = run(&mut ccworld(&dir.0, &["hook"])).unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, b"");
}

#[test]
fn unknown_command_exits_2_and_says_why_on_stderr() {
    let dir = TempDir::new("bogus").unwrap();
    let out = run(&mut ccworld(&dir.0, &["bogus"])).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, b"");
    assert!(String::from_utf8(out.stderr).unwrap().contains("bogus"));
}

#[test]
fn live_bench_runs_end_to_end_and_cleans_up() {
    let dir = TempDir::new("live").unwrap();
    let mut cmd = ccworld(&dir.0, &["bench", "--frames", "1", "--live", "1"]);
    let out = run(cmd.env("HOME", &dir.0).env("TMPDIR", &dir.0)).unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("frames 1 ") && text.contains("live: first frame"),
        "{text}"
    );
    let left: Vec<_> = fs::read_dir(&dir.0).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn hook_and_statusline_survive_text_that_is_not_utf8() {
    let dir = TempDir::new("bytes").unwrap();
    let bad = OsStr::from_bytes(b"\xff");
    let hook = run(ccworld(&dir.0, &["hook"]).env("BAD", bad).arg(bad)).unwrap();
    assert_eq!(hook.status.code(), Some(0));
    assert_eq!(hook.stdout, b"");
    let line = run(ccworld(&dir.0, &["statusline", "--", "echo hi"]).env("BAD", bad)).unwrap();
    assert_eq!(line.status.code(), Some(0));
    assert_eq!(line.stdout, b"hi\n");
    let line = run(ccworld(&dir.0, &["statusline", "--", "echo hi"]).arg(bad)).unwrap();
    assert_eq!(line.status.code(), Some(0));
    assert!(line.stdout.starts_with(b"hi "));
}

/// A terminal that shows nothing and waits for a signal; it lives only in the signal child.
struct Waiting(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl ccworld_term::Terminal for Waiting {
    fn size(&self) -> (u16, u16) {
        (80, 24)
    }
    fn caps(&self) -> ccworld_term::Caps {
        ccworld_term::Caps::default()
    }
    fn poll_input(&mut self, wait: std::time::Duration) -> Vec<ccworld_term::Input> {
        std::thread::sleep(wait.min(std::time::Duration::from_millis(20)));
        Vec::new()
    }
    fn present(&mut self, _: &ccworld_term::Frame) -> std::io::Result<()> {
        Ok(())
    }
    fn notify(&mut self, _: &ccworld_term::Notification) -> std::io::Result<()> {
        Ok(())
    }
    fn focus_session(&mut self, _: u32) {}
    fn request_focused(&mut self, _: &[u32]) {}
    fn remote_status(&self) -> Option<String> {
        None
    }
    fn signalled(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// The child half of `sigterm_ends_a_run_with_143`: does nothing unless the parent asked.
#[test]
fn signal_child() {
    let Some(home) = std::env::var_os("CCWORLD_SIGNAL_CHILD_HOME") else {
        return;
    };
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    ccworld_term::kitty::register_signals(&flag).unwrap();
    let env = BTreeMap::from([("HOME".to_string(), home.to_string_lossy().into_owned())]);
    let uid = std::os::unix::fs::MetadataExt::uid(&fs::metadata(&home).unwrap());
    let open = |_: &ccworld_term::OpenArgs| -> std::io::Result<Box<dyn ccworld_term::Terminal>> {
        println_flushed("ready");
        Ok(Box::new(Waiting(flag.clone())))
    };
    let clock = || ccworld::clock::now_ms();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = ccworld::commands::Ctx {
        env,
        stdin: &mut std::io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
    };
    let code = ccworld::commands::run_command(ccworld::cli::Command::Run, &mut ctx);
    println_flushed(&format!("code {code}"));
}

fn println_flushed(text: &str) {
    let mut out = std::io::stdout();
    out.write_all(format!("{text}\n").as_bytes()).ok();
    out.flush().ok();
}

#[test]
fn sigterm_ends_a_run_with_143() {
    let dir = TempDir::new("signal").unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "signal_child", "--nocapture", "--test-threads=1"])
        .env("CCWORLD_SIGNAL_CHILD_HOME", &dir.0)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut seen = Vec::new();
    for line in lines.by_ref() {
        let line = line.unwrap();
        if line.ends_with("ready") {
            break;
        }
        seen.push(line);
    }
    // Only the child gets the signal, never this test process.
    let sent = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let said: Vec<String> = lines.map(Result::unwrap).collect();
    assert!(said.contains(&"code 143".to_string()), "{said:?}");
    child.wait().unwrap();
}
