//! What `ccworld statusline` hands the user's own command, run as the real binary. It must
//! not know how the payload is parsed.

use std::fs;
use std::io::Write;
use std::process::{Output, Stdio};

#[cfg(test)]
#[path = "support/env.rs"]
mod env;
#[cfg(test)]
#[path = "support/scratch.rs"]
mod scratch;

use env::hermetic;
use scratch::Scratch;

/// Runs the binary with HOME at `home` and `input` on standard input, fed from a thread;
/// also returns how many bytes the child accepted.
#[cfg(test)]
fn run(home: &Scratch, args: &[&str], input: Vec<u8>) -> (Output, usize) {
    let mut cmd = hermetic(env!("CARGO_BIN_EXE_ccworld"));
    cmd.args(args)
        .current_dir(home.path())
        .env("HOME", home.path());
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
    let dir = Scratch::new("sl-big").unwrap();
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
    let saved = dir
        .path()
        .join(".local/state/ccworld/statusline/sess-sl.json");
    assert!(fs::read_to_string(saved).unwrap().contains("sess-sl"));
}
