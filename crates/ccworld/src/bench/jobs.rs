//! The report of a live run's ticks: what each polling job took, and the whole tick judged
//! against the frame-cost budget.
//!
//! Must not know: how the times were taken.

use std::io::{self, Write};

use super::budget::{self, Budget};
use super::figure::{Figure, Unit};
use super::stats;
use crate::app::marks::{JOBS, Times};
use crate::app::run::TICK_MS;

/// The mean and 99th percentile of the whole ticks, in microseconds.
fn whole(times: &Times) -> (u64, u64) {
    let all = stats(&mut times.ticks_us.clone());
    (all.mean, all.p99)
}

/// `sum_us` over the ticks recorded.
fn mean_of(times: &Times, sum_us: u64) -> u64 {
    sum_us / (times.ticks_us.len() as u64).max(1)
}

/// The figures of `times`: three recorded for each job, then the whole tick's mean and p99.
pub fn figures(times: &Times, scenario: &str) -> Vec<Figure> {
    let mut out = Vec::new();
    for (job, tally) in JOBS.into_iter().zip(times.jobs) {
        let scenario = format!("{scenario}: {}", job.name());
        for (key, value, unit) in [
            ("job_mean", mean_of(times, tally.sum_us), Unit::Us),
            ("job_max", tally.max_us, Unit::Us),
            ("job_ticks", tally.ran, Unit::Count),
        ] {
            out.push(Figure::recorded(key, &scenario, value, unit));
        }
    }
    let (mean, p99) = whole(times);
    let judged = |key, budget: &Budget, value| Figure {
        key,
        ..Figure::judged(budget, scenario, value)
    };
    out.push(judged("tick_mean", &budget::FRAME_MEAN, mean));
    out.push(judged("tick_p99", &budget::FRAME_P99, p99));
    out
}

/// Writes the job table and the whole tick's line. A job's share of a core is its time over
/// the time of the ticks; it is wall time, so a wait for another process counts too.
pub fn write(times: &Times, out: &mut dyn Write) -> io::Result<()> {
    writeln!(
        out,
        "job · mean us a tick · largest us · ticks run · % of a core"
    )?;
    let ticks = times.ticks_us.len() as u64;
    for (job, tally) in JOBS.into_iter().zip(times.jobs) {
        // Thousandths of a percent.
        let share = tally.sum_us * 100 / (ticks * TICK_MS).max(1);
        writeln!(
            out,
            "{} · {} · {} · {} · {}.{:03}",
            job.name(),
            mean_of(times, tally.sum_us),
            tally.max_us,
            tally.ran,
            share / 1000,
            share % 1000,
        )?;
    }
    let (mean, p99) = whole(times);
    writeln!(out, "tick: {ticks} ticks · mean {mean} us · p99 {p99} us")
}

#[cfg(test)]
mod tests;
