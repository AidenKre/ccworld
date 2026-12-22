//! Runs the built binary's `status` over a hand-written home directory, with no terminal.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// A scratch home directory, removed on drop (`testutil` is not reachable from `tests/`).
struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> std::io::Result<Home> {
        let dir = std::env::temp_dir().join(format!("ccw-status-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join(".claude/sessions"))?;
        Ok(Home(dir))
    }

    /// `ccworld status` and `args`, with only HOME, PATH and the coverage variables set.
    fn status(&self, args: &[&str]) -> std::io::Result<Output> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ccworld"));
        cmd.env_clear()
            .arg("status")
            .args(args)
            .env("HOME", &self.0)
            .stdin(Stdio::null());
        for (key, value) in std::env::vars() {
            let coverage = key == "LLVM_PROFILE_FILE" || key.starts_with("CARGO_LLVM_COV");
            if key == "PATH" || coverage {
                cmd.env(key, value);
            }
        }
        cmd.output()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn status_of_an_empty_home_is_an_empty_list_and_exit_0() {
    let home = Home::new("empty").unwrap();
    let out = home.status(&["--json"]).unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    assert_eq!(out.stdout, b"{\"sessions\":[],\"truncated\":false}\n");
}

#[test]
fn status_of_a_fixture_session_parses_back() {
    let home = Home::new("one").unwrap();
    // The session must belong to a live process; this one is.
    let pid = std::process::id();
    let session = format!(
        r#"{{"pid":{pid},"sessionId":"fixture-1","cwd":"/work/boat","name":"skiff","status":"busy"}}"#
    );
    fs::write(home.0.join(format!(".claude/sessions/{pid}.json")), session).unwrap();
    let out = home.status(&["--json"]).unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    let text = String::from_utf8(out.stdout).unwrap();
    let value = ccworld_json::parse(&text).unwrap();
    let want = ccworld_json::parse(
        r#"{"sessions":[{"id":"fixture-1","name":"skiff","folder":"boat","state":"working","since_s":0}],"truncated":false}"#,
    )
    .unwrap();
    assert_eq!(value, want);
}

#[test]
fn status_that_cannot_list_the_sessions_exits_1_and_prints_nothing() {
    let home = Home::new("unlistable").unwrap();
    let sessions = home.0.join(".claude/sessions");
    fs::remove_dir(&sessions).unwrap();
    fs::write(&sessions, "").unwrap();
    let out = home.status(&["--json"]).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"");
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.starts_with("ccworld: cannot list the sessions"),
        "{said}"
    );
}

#[test]
fn status_without_json_is_a_usage_error() {
    let home = Home::new("usage").unwrap();
    let out = home.status(&[]).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, b"");
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("usage: ccworld"), "{said}");
}

#[test]
fn status_lists_a_session_whose_process_predates_its_file() {
    let home = Home::new("older").unwrap();
    // The process is this test, which started before the file says the session did; the file
    // says the session started a minute from now, as one waiting at the trust prompt would.
    let pid = std::process::id();
    let now_ms = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let started = now_ms + 60_000;
    let session = format!(
        r#"{{"pid":{pid},"sessionId":"waiting-1","cwd":"/work/dock","name":"pier","startedAt":{started},"status":"busy"}}"#
    );
    fs::write(home.0.join(format!(".claude/sessions/{pid}.json")), session).unwrap();
    let out = home.status(&["--json"]).unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains(r#""id":"waiting-1""#), "{text}");
}
