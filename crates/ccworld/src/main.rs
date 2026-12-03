//! ccworld: entry point.

use std::io::{self, Write};
use std::process::ExitCode;

/// Writes the program name and version, the only thing a bare run does so far.
fn run(out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "ccworld {}", env!("CARGO_PKG_VERSION"))
}

fn main() -> ExitCode {
    match run(&mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn run_writes_name_and_version_on_one_line() {
        let mut out = Vec::new();
        run(&mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text, format!("ccworld {}\n", env!("CARGO_PKG_VERSION")));
    }
}
