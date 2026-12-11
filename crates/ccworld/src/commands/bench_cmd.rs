//! The `bench` command: runs the bench's sections, the matrix of scenarios and the live bench
//! as asked, with `--all` the live bench at every window size, and with `--check` judges what
//! they measured.
//!
//! Must not know: how a section measures, or what a budget is.

use std::io::{self, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use super::{Ctx, fail, profile_cmd, program, say, temp_dir};
use crate::bench::commands_cost;
use crate::bench::figure::{
    Figure, MEASUREMENTS, OUTSIDE_LIVE, Plan, SECTIONS, Section, keep_smallest_times, write_json,
    write_verdicts,
};
use crate::bench::gauge::Footprint;
use crate::bench::live::{Host, LiveShape, LiveSpec, paths_of, run_live, write_details};
use crate::bench::parts;
use crate::bench::scenario::{Matrix, Scenario};
use crate::bench::snow;
use crate::profile::{MAX_FILE_BYTES, Reader};
use crate::sys::read_capped;

mod sizes;

/// The seconds of the further live runs of `--check`: only their times are used, and the one
/// time of a live run, to the first frame, is over at its start.
const AGAIN_SECS: u32 = 1;

/// Runs the live bench once as specified, printing to the writer; the flag says whether
/// anything printed will be shown.
type Live = fn(&mut Ctx, LiveSpec, bool, &mut dyn Write) -> Result<Vec<Figure>, String>;

/// Measures one scenario for the ticks given, printing its line.
type Row = fn(Scenario, u32, &mut dyn Write) -> io::Result<Vec<Figure>>;

/// What a run measures with.
#[derive(Clone, Copy)]
struct With<'a> {
    /// The sections, taken when the matrix is not narrowed.
    sections: &'a [Section],
    /// The sections a plain `bench --live` leaves out.
    outside_live: &'a [Section],
    /// Measures a scenario of the matrix.
    row: Row,
    /// The live bench.
    live: Live,
    /// The live bench at another window size, in a process of its own.
    size: SizeRun,
}

/// Runs the live bench of the specification and returns the figures of its memory and ticks.
type SizeRun = fn(&mut Ctx, LiveSpec) -> Result<Vec<Figure>, String>;

/// What the command line asked for.
#[derive(Clone, Copy)]
pub(super) struct Asked {
    /// What each section measures.
    pub plan: Plan,
    /// Seconds of live measurement, if requested.
    pub live_secs: Option<u32>,
    /// The sessions of the live measurement.
    pub shape: LiveShape,
    /// Judge the figures against the budgets.
    pub check: bool,
    /// Which scenarios to measure.
    pub matrix: Matrix,
    /// Print one JSON object holding every figure and its verdict, and nothing else.
    pub json: bool,
}

/// Measures; the exit status is 1 when a section fails or `--check` finds a budget broken.
pub(super) fn bench(ctx: &mut Ctx, asked: Asked) -> u8 {
    let with = With {
        sections: SECTIONS,
        outside_live: OUTSIDE_LIVE,
        row: parts::row,
        live,
        size: sizes::run,
    };
    bench_with(ctx, asked, with)
}

/// `bench` over the sections, scenarios and live bench given.
fn bench_with(ctx: &mut Ctx, asked: Asked, with: With) -> u8 {
    match measure(ctx, asked, with) {
        Ok(over) => u8::from(over),
        Err(message) => fail(ctx, &message),
    }
}

/// Runs everything once, printing; with `--check` runs it again, silently, and writes the
/// verdicts. True when `--check` was asked and one says `over`.
fn measure(ctx: &mut Ctx, asked: Asked, with: With) -> Result<bool, String> {
    let spec = |secs| LiveSpec {
        secs,
        sessions: asked.shape.sessions,
        busy: asked.shape.busy,
        size: asked.shape.size.unwrap_or(LiveSpec::default().size),
        ..LiveSpec::default()
    };
    // The live run is made first, while the process holds nothing of the other measurements,
    // since its memory is one of its figures; what it prints is kept and shown after them.
    let mut printed = Vec::new();
    let live = asked
        .live_secs
        .map(|secs| (with.live)(ctx, spec(secs), !asked.json, &mut printed));
    let mut sink = io::sink();
    let out: &mut dyn Write = if asked.json {
        &mut sink
    } else {
        &mut *ctx.stdout
    };
    let mut figures = run_all(with, asked, out)?;
    out.write_all(&printed).map_err(|e| failed(&e))?;
    // A live run that failed is told of only now, after the reports that did come.
    figures.extend(live.transpose()?.unwrap_or_default());
    for _ in 1..if asked.check { MEASUREMENTS } else { 1 } {
        let mut again = run_all(with, asked, &mut io::sink())?;
        if asked.live_secs.is_some() {
            let short = (with.live)(ctx, spec(AGAIN_SECS), false, &mut io::sink())?;
            // A tick's figures over a second's five ticks are not those of the run.
            again.extend(
                short
                    .into_iter()
                    .filter(|f| !f.key.starts_with("tick_") && !f.key.starts_with("job_")),
            );
        }
        keep_smallest_times(&mut figures, &again);
    }
    let live_spec = asked.live_secs.map(spec);
    if let Some(spec) = live_spec.filter(|_| asked.matrix == Matrix::All) {
        for size in sizes::others(spec) {
            figures.extend((with.size)(ctx, size)?);
        }
    }
    let over = if asked.json {
        let missing = live_spec.map(|spec| sizes::missing(&figures, spec));
        write_json(&figures, &missing.unwrap_or_default(), ctx.stdout)
    } else {
        if let Some(spec) = live_spec {
            sizes::write_table(&figures, spec, ctx.stdout).map_err(|e| failed(&e))?;
        }
        if asked.check {
            write_verdicts(&figures, ctx.stdout)
        } else {
            Ok(false)
        }
    };
    Ok(over.map_err(|e| failed(&e))? && asked.check)
}

/// What is said when the bench cannot run or print.
fn failed(e: &io::Error) -> String {
    format!("ccworld: bench failed: {e}")
}

/// Whether the scenarios are measured. A plain `bench` or `bench --live` takes none: the
/// matrix costs a start-up for each of its scenarios, and the process CPU of a live run is
/// measured around the command.
fn takes_matrix(asked: Asked) -> bool {
    asked.check || asked.json || asked.matrix != Matrix::Standard
}

/// The figures of the sections, unless the matrix is narrowed, and of the scenarios taken,
/// each printing to `out`.
fn run_all(with: With, asked: Asked, out: &mut dyn Write) -> Result<Vec<Figure>, String> {
    let mut figures = Vec::new();
    // One window size asked for is a live run and nothing else.
    if asked.shape.size.is_some() {
        return Ok(figures);
    }
    if asked.matrix.with_sections() {
        let plain_live = asked.live_secs.is_some() && !takes_matrix(asked);
        let outside = if plain_live { &[] } else { with.outside_live };
        for section in with.sections.iter().chain(outside) {
            figures.extend(section(asked.plan, out).map_err(|e| failed(&e))?);
        }
    }
    let scenarios = if takes_matrix(asked) {
        asked.matrix.scenarios(asked.plan.schedule)
    } else {
        Vec::new()
    };
    for scenario in scenarios {
        let row = (with.row)(scenario, asked.plan.frames, out);
        figures.extend(row.map_err(|e| failed(&e))?);
    }
    snow::write_alone(&figures, out).map_err(|e| failed(&e))?;
    Ok(figures)
}

/// Runs the app live over synthetic state in a directory of its own, removed afterwards, and
/// prints what it measured to `out`. With `report` the profiler runs too, if asked for, and
/// its last line is printed.
fn live(
    ctx: &mut Ctx,
    spec: LiveSpec,
    report: bool,
    out: &mut dyn Write,
) -> Result<Vec<Figure>, String> {
    let failed = |e: io::Error| format!("ccworld: live bench failed: {e}");
    let root = temp_dir(&ctx.env).join(format!("ccworld-bench-{}", std::process::id()));
    let ps = program(&ctx.env, "ps");
    let host = Host {
        reader: Reader::system(ctx.proc_exists, ps.as_deref()),
        footprint: Footprint::system(ctx.proc_exists, program(&ctx.env, "footprint")),
        proc_exists: ctx.proc_exists,
        ps,
        date: program(&ctx.env, "date"),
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
    let result = run_live(&root, &spec, host, counters, out).and_then(|r| {
        let details = write_details(&r, &spec, out)?;
        let mut figures = r.figures;
        figures.extend(details);
        // A debug build's times say nothing of the program that is installed, and the
        // commands cost the same at every window size.
        if !cfg!(debug_assertions) && spec.size == LiveSpec::default().size {
            let mut child = commands_cost::child(&ctx.exe, &root);
            figures.extend(commands_cost::measure(&mut child, out)?);
        }
        Ok(figures)
    });
    profile_cmd::end(profiler); // writes the final summary, read next
    let text = run_file.and_then(|p| read_capped(&p, MAX_FILE_BYTES).ok().flatten());
    if let Some(line) = text.as_deref().and_then(|t| t.lines().last()) {
        say(out, &format!("profile: {line}"));
    }
    remove_all(&root);
    result.map_err(failed)
}

/// Removes `dir` and what is in it; one that is already gone is fine.
fn remove_all(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) | Err(_) => {}
    }
}

#[cfg(test)]
mod tests;
