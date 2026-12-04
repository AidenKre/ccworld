//! Runs the built binary with a cleared environment: the subcommands the first build ships.

use std::fs;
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
