//! Runs the built binary, so a change that stops it starting fails a test.

use std::process::Command;

#[test]
fn bare_run_exits_cleanly_and_names_itself() {
    let output = Command::new(env!("CARGO_BIN_EXE_ccworld"))
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.starts_with("ccworld "),
        "unexpected output: {stdout:?}"
    );
}
