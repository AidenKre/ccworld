//! Parses what follows `bench`.
//!
//! Must not know: what the bench measures.

use super::{Command, number};

/// Reads `--frames N` and `--live SECS`, each with its range checked, and `--check`.
pub fn parse_bench(rest: &[String]) -> Result<Command, String> {
    let (mut frames, mut live_secs, mut check) = (100, None, false);
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--frames" => frames = number(it.next(), "--frames", 10_000)?,
            "--live" => live_secs = Some(number(it.next(), "--live", 3600)?),
            "--check" => check = true,
            other => return Err(format!("unknown argument '{other}' for 'bench'")),
        }
    }
    Ok(Command::Bench {
        frames,
        live_secs,
        check,
    })
}
