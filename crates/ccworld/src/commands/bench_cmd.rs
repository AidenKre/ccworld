//! The `bench` command: runs the bench's sections, then the live bench if asked, and with
//! `--check` judges what they measured.
//!
//! Must not know: how a section measures, or what a budget is.

use std::io::{self, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use super::{Ctx, fail, profile_cmd, say, temp_dir};
use crate::bench::figure::{
    Figure, MEASUREMENTS, SECTIONS, Section, keep_smallest_times, write_verdicts,
};
use crate::bench::live::{LiveSpec, paths_of, run_live};
use crate::profile::MAX_FILE_BYTES;
use crate::sys::read_capped;

/// The seconds of the further live runs of `--check`: only their times are used, and the one
/// time of a live run, to the first frame, is over at its start.
const AGAIN_SECS: u32 = 1;

/// Runs the live bench once for the seconds given; the flag says whether it prints.
type Live = fn(&mut Ctx, u32, bool) -> Result<Vec<Figure>, String>;

/// What the command line asked for.
#[derive(Clone, Copy)]
pub(super) struct Asked {
    /// Frames each section records.
    pub frames: u32,
    /// Seconds of live measurement, if requested.
    pub live_secs: Option<u32>,
    /// Judge the figures against the budgets.
    pub check: bool,
}

/// Measures; the exit status is 1 when a section fails or `--check` finds a budget broken.
pub(super) fn bench(ctx: &mut Ctx, asked: Asked) -> u8 {
    bench_with(ctx, asked, SECTIONS, live)
}

/// `bench` over the sections and live bench given.
fn bench_with(ctx: &mut Ctx, asked: Asked, sections: &[Section], live: Live) -> u8 {
    match measure(ctx, asked, sections, live) {
        Ok(over) => u8::from(over),
        Err(message) => fail(ctx, &message),
    }
}

/// Runs everything once, printing; with `--check` runs it again, silently, and writes the
/// verdicts. True when one says `over`.
fn measure(ctx: &mut Ctx, asked: Asked, sections: &[Section], live: Live) -> Result<bool, String> {
    let mut figures = run_sections(sections, asked.frames, ctx.stdout)?;
    if let Some(secs) = asked.live_secs {
        figures.extend(live(ctx, secs, true)?);
    }
    if !asked.check {
        return Ok(false);
    }
    for _ in 1..MEASUREMENTS {
        let mut again = run_sections(sections, asked.frames, &mut io::sink())?;
        if asked.live_secs.is_some() {
            again.extend(live(ctx, AGAIN_SECS, false)?);
        }
        keep_smallest_times(&mut figures, &again);
    }
    write_verdicts(&figures, ctx.stdout).map_err(|e| failed(&e))
}

/// What is said when the bench cannot run or print.
fn failed(e: &io::Error) -> String {
    format!("ccworld: bench failed: {e}")
}

/// The figures of every section, each printing to `out`.
fn run_sections(
    sections: &[Section],
    frames: u32,
    out: &mut dyn Write,
) -> Result<Vec<Figure>, String> {
    let mut figures = Vec::new();
    for section in sections {
        figures.extend(section(frames, out).map_err(|e| failed(&e))?);
    }
    Ok(figures)
}

/// Runs the app live over synthetic state in a directory of its own, removed afterwards. With
/// `report` it prints the live line and, if profiling is on, the profile's last one.
fn live(ctx: &mut Ctx, secs: u32, report: bool) -> Result<Vec<Figure>, String> {
    let failed = |e: io::Error| format!("ccworld: live bench failed: {e}");
    let root = temp_dir(&ctx.env).join(format!("ccworld-bench-{}", std::process::id()));
    let spec = LiveSpec {
        secs,
        ..LiveSpec::default()
    };
    // `create` fails on a name that exists, so a directory or link another user planted at
    // the predictable name is never written through nor removed.
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .map_err(failed)?;
    let started = if report {
        profile_cmd::start(ctx, &paths_of(&root), false, None)
    } else {
        Ok(None)
    };
    if let Err(reason) = &started {
        remove_all(&root);
        return Err(reason.clone());
    }
    let profiler = started.unwrap_or_default();
    let counters = profiler.as_ref().map(crate::profile::Guard::counters);
    let run_file = profiler.as_ref().map(|guard| guard.path().to_path_buf());
    let mut sink = io::sink();
    let out: &mut dyn Write = if report { &mut *ctx.stdout } else { &mut sink };
    let result = run_live(&root, &spec, counters, out);
    profile_cmd::end(profiler); // writes the final summary, read next
    let text = run_file.and_then(|p| read_capped(&p, MAX_FILE_BYTES).ok().flatten());
    if let Some(line) = text.as_deref().and_then(|t| t.lines().last()) {
        say(ctx.stdout, &format!("profile: {line}"));
    }
    remove_all(&root);
    result.map(|r| r.figures).map_err(failed)
}

/// Removes `dir` and what is in it; one that is already gone is fine.
fn remove_all(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) | Err(_) => {}
    }
}

#[cfg(test)]
mod tests;
