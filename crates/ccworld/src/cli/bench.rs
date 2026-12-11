//! Parses what follows `bench`.
//!
//! Must not know: what the bench measures.

use super::{Command, number};
use crate::bench::schedule::Schedule;

/// Reads `--frames N` and `--live SECS`, each with its range checked, `--fps 5|10` and
/// `--check`.
pub fn parse_bench(rest: &[String]) -> Result<Command, String> {
    let (mut frames, mut live_secs, mut check) = (100, None, false);
    let mut schedule = Schedule::default();
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--frames" => frames = number(it.next(), "--frames", 10_000)?,
            "--live" => live_secs = Some(number(it.next(), "--live", 3600)?),
            "--fps" => {
                let fps = it.next().and_then(|v| v.parse().ok());
                schedule = fps
                    .and_then(Schedule::of_fps)
                    .ok_or("--fps needs 5 or 10")?;
            }
            "--check" => check = true,
            other => return Err(format!("unknown argument '{other}' for 'bench'")),
        }
    }
    Ok(Command::Bench {
        frames,
        schedule,
        live_secs,
        check,
    })
}

#[cfg(test)]
mod tests;
