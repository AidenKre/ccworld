//! What `ccworld statusline` hands the user's own command, run as the real binary. It must
//! not know how the payload is parsed.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// A scratch directory used as HOME, removed on drop.
struct TempDir(PathBuf);

#[cfg(test)]
impl TempDir {
    fn new(tag: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("ccw-sl-{tag}-{}", std::process::id()));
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

/// Runs the binary with HOME at `home` and `input` on standard input, fed from a thread;
/// also returns how many bytes the child accepted.
#[cfg(test)]
fn run(home: &TempDir, args: &[&str], input: Vec<u8>) -> (Output, usize) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ccworld"));
    cmd.env_clear()
        .args(args)
        .current_dir(&home.0)
        .env("HOME", &home.0);
    for (key, value) in std::env::vars() {
        if key == "PATH" || key == "LLVM_PROFILE_FILE" || key.starts_with("CARGO_LLVM_COV") {
            cmd.env(key, value);
        }
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        let mut sent = 0;
        for chunk in input.chunks(64 * 1024) {
            if pipe.write_all(chunk).is_err() {
                break;
            }
            sent += chunk.len();
        }
        sent
    });
    let out = child.wait_with_output().unwrap();
    (out, writer.join().unwrap())
}

#[test]
fn statusline_pipes_a_two_mib_payload_to_the_original_whole_and_saves_its_snapshot() {
    let dir = TempDir::new("sl-big");
    let mut body = br#"{"session_id":"sess-sl","rate_limits":{"five_hour":{"used_percentage":61,"resets_at":1000}},"pad":""#.to_vec();
    body.resize(2 << 20, b'b');
    body.extend_from_slice(b"\"}");
    let (out, sent) = run(&dir, &["statusline", "--", "cat"], body.clone());
    assert_eq!(sent, body.len());
    assert_eq!(out.status.code(), Some(0));
    assert!(
        out.stdout == body,
        "the original did not get the same bytes"
    );
    let saved = dir.0.join(".local/state/ccworld/statusline/sess-sl.json");
    assert!(fs::read_to_string(saved).unwrap().contains("sess-sl"));
}
