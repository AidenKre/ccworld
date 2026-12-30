//! What the text report says of where its CPU and memory figures come from: the runs' own
//! totals or the readings in their files, and how much of the time those cover when some are
//! missing (docs/decisions/0235).
//!
//! Must not know: files, or how a table is drawn.

use std::fmt::Write as _;

use super::super::summary::PCT_SCALE;
use super::Report;
use super::render::{WIDTH, duration, show, wrap};
use super::rows::Unit;

/// Whether readings that cover `read` of `time` milliseconds leave enough out to say so: a
/// run's first and last seconds have none whatever its length, so under 95% counts.
fn missing(read: u64, time: u64) -> bool {
    u128::from(read) * 100 < u128::from(time) * 95
}

/// `1h 00m 00s of 2h 00m 00s (50.00%)`.
fn cover(read: u64, time: u64) -> String {
    let share = u128::from(read) * u128::from(PCT_SCALE) / u128::from(time.max(1));
    format!(
        "{} of {} ({})",
        duration(read),
        duration(time),
        show(Unit::PctX100, u64::try_from(share).ok()),
    )
}

/// Where the CPU and memory figures come from, and how much of the time the readings behind
/// them cover when some are missing (decision 0235).
pub(super) fn notes(report: &Report) -> String {
    let a = &report.all;
    let mut out = String::new();
    let samples_only = report.runs - report.from_totals;
    if report.from_totals > 0 {
        out.push_str(&wrap(
            &format!(
                "CPU mean, its profiler share and RSS mean and peak are from the totals of \
{} of {} run{}, which hold every second. The rest is from the readings in the run files.",
                report.from_totals,
                report.runs,
                if report.runs == 1 { "" } else { "s" },
            ),
            WIDTH,
        ));
    }
    if missing(a.cpu_read_ms, a.time_ms) {
        let mut text = format!(
            "CPU readings are missing: those left cover {}. CPU p95 and max, and CPU in the \
tables below, rest on them only.",
            cover(a.cpu_read_ms, a.time_ms),
        );
        if samples_only > 0 {
            write!(
                text,
                " So does the CPU mean of {samples_only} run{} with no totals.",
                if samples_only == 1 { "" } else { "s" },
            )
            .ok();
        }
        out.push_str(&wrap(&text, WIDTH));
    }
    if a.footprint_mean.is_some() && missing(a.footprint_read_ms, a.time_ms) {
        out.push_str(&wrap(
            &format!(
                "Footprint readings are missing: those left cover {}, and every footprint \
figure and verdict rests on them only.",
                cover(a.footprint_read_ms, a.time_ms),
            ),
            WIDTH,
        ));
    }
    if out.is_empty() {
        out
    } else {
        format!("\n{out}")
    }
}

/// What is said under the drawn verdicts when the drawn time's CPU rests on part of it.
pub(super) fn drawn(report: &Report) -> String {
    let drawn = &report.drawn;
    let part = drawn.time_ms < report.all.time_ms;
    if !part || !missing(drawn.cpu_read_ms, drawn.time_ms) {
        return String::new();
    }
    wrap(
        &format!(
            "Drawn CPU readings are missing: it is judged on those covering {}, while the CPU \
mean at the top is of the whole time, hidden included.",
            cover(drawn.cpu_read_ms, drawn.time_ms),
        ),
        WIDTH,
    )
}
