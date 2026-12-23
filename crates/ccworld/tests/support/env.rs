//! The environment of a program an integration test starts. It must not know which program it
//! is or what the test asks of it.

use std::ffi::OsStr;
use std::process::Command;

/// `program` with a cleared environment but for PATH and the coverage variables, without which
/// the lines a child runs are not counted. A test sets HOME and anything else it needs.
pub fn hermetic(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear();
    for (key, value) in std::env::vars() {
        let coverage = key == "LLVM_PROFILE_FILE" || key.starts_with("CARGO_LLVM_COV");
        if key == "PATH" || coverage {
            cmd.env(key, value);
        }
    }
    cmd
}
