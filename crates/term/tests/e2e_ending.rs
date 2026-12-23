//! Holds the end-to-end script's copies of the terminal's bytes to the constants of `tty`.
//! `make e2e` is not part of CI, so a stale copy would otherwise go unseen.
//!
//! Must not know: anything else about the script, or how it runs the binary.

use std::fmt::Write as _;

use ccworld_term::tty::{ENTER, LEAVE, UNMARK};

const SCRIPT: &str = include_str!("../../../scripts/e2e_pty_lib.py");

/// The line that assigns `bytes` to `name` as a Python literal.
fn assignment(name: &str, bytes: &[u8]) -> String {
    let mut line = format!("{name} = b\"");
    for &b in bytes {
        match b {
            b' '..=b'~' if b != b'"' && b != b'\\' => line.push(char::from(b)),
            _ => assert!(write!(line, "\\x{b:02x}").is_ok()),
        }
    }
    line.push('"');
    line
}

#[test]
fn the_e2e_script_copies_the_bytes_tty_writes() {
    let want = [
        assignment("ENTER", ENTER),
        assignment("LEAVE", LEAVE),
        assignment("UNMARK", UNMARK),
        "ENDING = LEAVE + UNMARK".to_owned(),
    ];
    for line in want {
        assert!(
            SCRIPT.lines().any(|l| l == line),
            "the script lacks: {line}"
        );
    }
}
