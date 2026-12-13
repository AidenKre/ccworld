//! Runs the built binary with a cleared environment: the subcommands the first build ships.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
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
    let want = format!(
        "ccworld {} ({})\n",
        env!("CARGO_PKG_VERSION"),
        ccworld::build::BUILD
    );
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

#[cfg(feature = "dev")]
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

#[test]
fn statusline_never_takes_its_shell_from_a_relative_path_entry() {
    let dir = TempDir::new("plant").unwrap();
    let bin = dir.0.join("bin");
    fs::create_dir(&bin).unwrap();
    for name in ["sh", "ps", "date"] {
        let plant = bin.join(name);
        fs::write(&plant, "#!/bin/sh\necho planted\n").unwrap();
        fs::set_permissions(&plant, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!(":bin:{}", std::env::var("PATH").unwrap());
    let mut cmd = ccworld(&dir.0, &["statusline", "--", "echo ours"]);
    let out = run(cmd.env("PATH", path)).unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ours\n");
}

#[test]
fn statusline_with_no_shell_on_path_fails_without_output() {
    let dir = TempDir::new("no-sh").unwrap();
    let mut cmd = ccworld(&dir.0, &["statusline", "--", "echo ours"]);
    let out = run(cmd.env("PATH", "/nonexistent-ccw")).unwrap();
    assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0));
}

/// Feeds `body` to the child's stdin until it stops reading; returns its output and the bytes sent.
fn feed(cmd: &mut Command, body: Vec<u8>) -> std::io::Result<(Output, usize)> {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut stdin = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let writer = std::thread::spawn(move || {
        let mut sent = 0;
        for chunk in body.chunks(64 * 1024) {
            if stdin.write_all(chunk).is_err() {
                break;
            }
            sent += chunk.len();
        }
        sent
    });
    let out = child.wait_with_output()?;
    let sent = writer.join().map_err(|_| std::io::ErrorKind::Other)?;
    Ok((out, sent))
}

#[test]
fn an_input_past_the_drain_cap_is_read_to_64_mib_and_no_further() {
    let dir = TempDir::new("drain").unwrap();
    let mut body = br#"{"hook_event_name":"Stop","session_id":"sess-big","pad":""#.to_vec();
    body.resize(70 << 20, b'a');
    let mut cmd = ccworld(&dir.0, &["hook"]);
    let (out, sent) = feed(cmd.env("HOME", &dir.0), body).unwrap();
    assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    assert!(sent >= 64 << 20, "only {sent} bytes were read");
    assert!(sent < 70 << 20, "all {sent} bytes were read");
}

/// A terminal that shows nothing and waits for a signal; it lives only in the signal child.
struct Waiting(std::sync::Arc<std::sync::atomic::AtomicUsize>);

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
    fn signalled(&self) -> Option<i32> {
        let number = self.0.load(std::sync::atomic::Ordering::SeqCst);
        i32::try_from(number).ok().filter(|n| *n != 0)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        println_flushed("restored");
    }
}

/// The child half of `a_signal_ends_a_run_as_that_signal_after_restoring`: does nothing unless the parent asked.
#[test]
fn signal_child() {
    let Some(home) = std::env::var_os("CCWORLD_SIGNAL_CHILD_HOME") else {
        return;
    };
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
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
        end_by_signal: &ccworld_term::end_by_signal,
    };
    let code = ccworld::commands::run_command(
        ccworld::cli::Command::Run {
            debug: false,
            profile: false,
        },
        &mut ctx,
    );
    println_flushed(&format!("code {code}"));
}

fn println_flushed(text: &str) {
    let mut out = std::io::stdout();
    out.write_all(format!("{text}\n").as_bytes()).ok();
    out.flush().ok();
}

/// Each termination signal sent to the child ends it as that signal, after the terminal was
/// given back; the status a shell reports is then 128 plus the number.
#[test]
fn a_signal_ends_a_run_as_that_signal_after_restoring() {
    use std::os::unix::process::ExitStatusExt;
    for (name, number) in [("TERM", 15), ("HUP", 1), ("QUIT", 3)] {
        let dir = TempDir::new(&format!("signal-{name}")).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "signal_child", "--nocapture", "--test-threads=1"])
            .env("CCWORLD_SIGNAL_CHILD_HOME", &dir.0)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        for line in lines.by_ref() {
            if line.unwrap().ends_with("ready") {
                break;
            }
        }
        // Only the child gets the signal, never this test process.
        let sent = Command::new("kill")
            .args([&format!("-{name}"), &child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let said: Vec<String> = lines.map(Result::unwrap).collect();
        let status = child.wait().unwrap();
        assert_eq!(said, ["restored"], "{name}");
        assert_eq!(status.signal(), Some(number), "{name}: {status:?}");
    }
}
