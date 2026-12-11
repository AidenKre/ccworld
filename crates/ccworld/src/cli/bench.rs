//! Parses what follows `bench`.
//!
//! Must not know: what the bench measures.

use super::{Command, number};
use crate::bench::live::LiveShape;
use crate::bench::scenario::{self, Matrix};
use crate::bench::schedule::Schedule;

/// Reads `--frames N` and `--live SECS`, each with its range checked, `--fps 5|10`,
/// `--sessions N` (0 to 20), `--busy`, `--check`, `--json`, and at most one of `--all`,
/// `--quick`, `--snow` and `--scenario NAME`. `--size COLSxROWS` needs `--live` and goes with
/// none of those.
pub fn parse_bench(rest: &[String]) -> Result<Command, String> {
    let (mut frames, mut live_secs, mut check, mut json) = (100, None, false, false);
    let (mut fps, mut matrix) = (None, Matrix::Standard);
    let mut shape = LiveShape::default();
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--frames" => frames = number(it.next(), "--frames", 10_000)?,
            "--live" => live_secs = Some(number(it.next(), "--live", 3600)?),
            "--fps" => {
                let asked = it.next().and_then(|v| v.parse().ok());
                fps = Some(
                    asked
                        .and_then(Schedule::of_fps)
                        .ok_or("--fps needs 5 or 10")?,
                );
            }
            "--sessions" => {
                let asked: Option<u32> = it.next().and_then(|v| v.parse().ok());
                shape.sessions = asked
                    .filter(|&n| n <= LiveShape::default().sessions)
                    .ok_or("--sessions needs a number from 0 to 20")?;
            }
            "--busy" => shape.busy = true,
            "--size" => shape.size = Some(window(it.next())?),
            "--check" => check = true,
            "--json" => json = true,
            "--all" => matrix = only(matrix, Matrix::All)?,
            "--quick" => matrix = only(matrix, Matrix::Quick)?,
            "--snow" => matrix = only(matrix, Matrix::Snow)?,
            "--scenario" => {
                let name = it.next().ok_or("--scenario needs a name")?;
                matrix = only(matrix, Matrix::One(scenario::find(name)?))?;
            }
            other => return Err(format!("unknown argument '{other}' for 'bench'")),
        }
    }
    if shape.size.is_some() {
        if live_secs.is_none() {
            return Err("--size needs --live".to_string());
        }
        if matrix != Matrix::Standard {
            return Err("--size does not go with --all, --quick or --scenario".to_string());
        }
    }
    if let Matrix::One(one) = matrix
        && fps.is_some_and(|f| f != one.schedule)
    {
        return Err("--fps does not match the rate in the scenario's name".to_string());
    }
    Ok(Command::Bench {
        frames,
        schedule: fps.unwrap_or_default(),
        live_secs,
        shape,
        check,
        matrix,
        json,
    })
}

/// The benched window size written as `COLSxROWS`; the error lists them.
fn window(asked: Option<&String>) -> Result<(u16, u16), String> {
    let name = |(cols, rows)| format!("{cols}x{rows}");
    scenario::windows()
        .find(|&size| asked.is_some_and(|a| *a == name(size)))
        .ok_or_else(|| {
            let names: Vec<String> = scenario::windows().map(name).collect();
            format!("--size needs one of {}", names.join(" "))
        })
}

/// `next`, unless scenarios were already chosen.
fn only(chosen: Matrix, next: Matrix) -> Result<Matrix, String> {
    if chosen == Matrix::Standard {
        Ok(next)
    } else {
        Err("choose one of --all, --quick, --snow and --scenario".to_string())
    }
}

#[cfg(test)]
mod tests;
