//! The live bench at every window size: each size but the usual one is run by a process of its
//! own, so that memory one size held is not counted against another (docs/decisions/0116), and
//! a line for each size says what it measured, or that it was not measured.
//!
//! Must not know: how a live run measures, or what a budget's number is.

use std::io::{self, Write};
use std::time::Duration;

use super::Ctx;
use crate::bench::carried::{CARRIED, figures_of};
use crate::bench::figure::Figure;
use crate::bench::live::{LiveSpec, scenario_of};
use crate::bench::scenario::windows;
use crate::sys;

/// How long a run may take beyond its seconds: the largest window takes several seconds to
/// build its scene, and a busy machine much longer.
const GRACE: Duration = Duration::from_secs(180);

/// The runs of `spec` at the sizes it does not have.
pub(super) fn others(spec: LiveSpec) -> impl Iterator<Item = LiveSpec> {
    windows()
        .filter(move |&size| size != spec.size)
        .map(move |size| LiveSpec { size, ..spec })
}

/// The arguments that make this program run `spec` alone and print its figures.
fn args(spec: LiveSpec) -> Vec<String> {
    let (cols, rows) = spec.size;
    let mut args: Vec<String> = [
        "bench",
        "--json",
        "--live",
        &spec.secs.to_string(),
        "--size",
        &format!("{cols}x{rows}"),
        "--sessions",
        &spec.sessions.to_string(),
    ]
    .map(String::from)
    .to_vec();
    if spec.busy {
        args.push("--busy".to_string());
    }
    args
}

/// Runs `spec` in a process of its own and returns its carried figures.
pub(super) fn run(ctx: &mut Ctx, spec: LiveSpec) -> Result<Vec<Figure>, String> {
    let (cols, rows) = spec.size;
    let failed = |why: String| format!("ccworld: live bench at {cols}x{rows} failed: {why}");
    let args = args(spec);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let deadline = Duration::from_secs(u64::from(spec.secs)) + GRACE;
    let exe = ctx.exe.to_string_lossy();
    let child =
        sys::run_with_deadline(&exe, &args, None, deadline).map_err(|e| failed(e.to_string()))?;
    if child.status != Some(0) {
        return Err(failed(format!("it ended with {:?}", child.status)));
    }
    figures_of(&String::from_utf8_lossy(&child.stdout), spec)
        .ok_or_else(|| failed("it printed no figures".to_string()))
}

/// The value of `key` for the run of `spec` in `figures`.
fn value(figures: &[Figure], spec: LiveSpec, key: &str) -> Option<u64> {
    let scenario = scenario_of(&spec);
    let found = figures
        .iter()
        .find(|f| f.key == key && f.scenario == scenario)?;
    Some(found.value)
}

/// Every size, as `spec` run at it, the usual one among them.
fn every(spec: LiveSpec) -> impl Iterator<Item = LiveSpec> {
    windows().map(move |size| LiveSpec { size, ..spec })
}

/// The sizes, as `COLSxROWS`, whose footprint or tick time `figures` lacks.
pub(super) fn missing(figures: &[Figure], spec: LiveSpec) -> Vec<String> {
    every(spec)
        .filter(|&at| {
            CARRIED
                .iter()
                .any(|(key, _)| value(figures, at, key).is_none())
        })
        .map(|at| format!("{}x{}", at.size.0, at.size.1))
        .collect()
}

/// Writes a line for each size: the footprint and tick time of its live run in `figures`,
/// or that they were not measured.
pub(super) fn write_table(
    figures: &[Figure],
    spec: LiveSpec,
    out: &mut dyn Write,
) -> io::Result<()> {
    for at in every(spec) {
        let of = |key| value(figures, at, key);
        let memory = match (
            of("footprint_mean"),
            of("footprint_median"),
            of("footprint_p99"),
        ) {
            (Some(mean), Some(median), Some(p99)) => {
                format!("footprint mean {mean} B · median {median} B · p99 {p99} B")
            }
            _ => "footprint not measured".to_string(),
        };
        let tick = match (of("tick_mean"), of("tick_p99")) {
            (Some(mean), Some(p99)) => format!("tick mean {mean} us · p99 {p99} us"),
            _ => "tick time not measured".to_string(),
        };
        let (cols, rows) = at.size;
        writeln!(out, "live size {cols}x{rows} · {memory} · {tick}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
