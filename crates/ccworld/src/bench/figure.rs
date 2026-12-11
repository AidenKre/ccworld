//! What the bench hands back: one figure per number measured, the list of sections that
//! measure them, and the verdict lines of `ccworld bench --check` (docs/decisions/0103).
//!
//! Must not know: how a section measures, or the clock.

use std::io::{self, Write};

use ccworld_json::write::quote;

use super::Stats;
use super::budget::{self, ALL, Budget, DECIDED};
use super::schedule::Schedule;

/// What a figure is counted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Microseconds.
    Us,
    /// Milliseconds.
    Ms,
    /// Bytes.
    Bytes,
    /// Kilobytes.
    Kb,
    /// Terminal cells.
    Cells,
    /// Percent times 100.
    PctX100,
    /// A plain count.
    Count,
}

impl Unit {
    /// True for a time, which other load can only lengthen.
    fn is_time(self) -> bool {
        matches!(self, Unit::Us | Unit::Ms)
    }

    /// What the JSON calls the unit.
    fn name(self) -> &'static str {
        match self {
            Unit::Us => "us",
            Unit::Ms => "ms",
            Unit::Bytes => "bytes",
            Unit::Kb => "kb",
            Unit::Cells => "cells",
            Unit::PctX100 => "pct_x100",
            Unit::Count => "count",
        }
    }

    /// `value` with its unit.
    fn show(self, value: u64) -> String {
        match self {
            Unit::Us => format!("{value} us"),
            Unit::Ms => format!("{value} ms"),
            Unit::Bytes => format!("{value} B"),
            Unit::Kb => format!("{value} KB"),
            Unit::Cells => format!("{value} cells"),
            Unit::PctX100 => format!("{}.{:02}%", value / 100, value % 100),
            Unit::Count => value.to_string(),
        }
    }
}

/// One measured number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figure {
    /// What was measured.
    pub key: &'static str,
    /// Under what: the fleet, window or input.
    pub scenario: String,
    /// The number, in `unit`.
    pub value: u64,
    /// What `value` is counted in.
    pub unit: Unit,
    /// The key of the budget it is judged against; `None` for a figure with no stated budget.
    pub budget: Option<&'static str>,
}

impl Figure {
    /// A figure judged against `budget`, whose key and unit it takes.
    pub fn judged(budget: &Budget, scenario: &str, value: u64) -> Figure {
        Figure {
            budget: Some(budget.key),
            ..Figure::recorded(budget.key, scenario, value, budget.unit)
        }
    }

    /// A figure with no stated budget.
    pub fn recorded(key: &'static str, scenario: &str, value: u64, unit: Unit) -> Figure {
        Figure {
            key,
            scenario: scenario.to_string(),
            value,
            unit,
            budget: None,
        }
    }
}

/// The mean share of a window of `window` cells changed by `frames` frames that wrote `cells`
/// in all, in hundredths of a percent. Rounded up, and only once: a mean rounded down first
/// would let a little over "at most" pass.
pub fn share_x100(cells: u64, frames: u64, window: u64) -> u64 {
    (cells * 10_000).div_ceil((frames * window).max(1))
}

/// The figures of a line of steady-state frames that changed a mean `share` of the window, as
/// [`share_x100`] gives it: the means and the p99 the budgets are stated for, and the rest of
/// what the line prints.
pub fn steady(scenario: &str, share: u64, us: Stats, cells: Stats, bytes: Stats) -> Vec<Figure> {
    vec![
        Figure::judged(&budget::FRAME_MEAN, scenario, us.mean),
        Figure::judged(&budget::FRAME_P99, scenario, us.p99),
        Figure::recorded("cells_mean", scenario, cells.mean, Unit::Cells),
        Figure::recorded("cells_p95", scenario, cells.p95, Unit::Cells),
        Figure::judged(&budget::CHANGED_CELLS, scenario, share),
        Figure::judged(&budget::BYTES_PER_FRAME, scenario, bytes.mean),
        Figure::recorded("bytes_p95", scenario, bytes.p95, Unit::Bytes),
        Figure::recorded("bytes_max", scenario, bytes.max, Unit::Bytes),
    ]
}

/// The figures of a line of start-up frames, none of them judged: the budgets are for the
/// steady state.
pub fn startup(scenario: &str, us: Stats, cells: Stats, bytes: Stats) -> Vec<Figure> {
    [
        ("frame_us_mean", us.mean, Unit::Us),
        ("frame_us_max", us.max, Unit::Us),
        ("cells_mean", cells.mean, Unit::Cells),
        ("cells_max", cells.max, Unit::Cells),
        ("bytes_mean", bytes.mean, Unit::Bytes),
        ("bytes_max", bytes.max, Unit::Bytes),
    ]
    .map(|(key, value, unit)| Figure::recorded(key, scenario, value, unit))
    .to_vec()
}

/// What every section is told to measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Ticks recorded: as many frames at 5 a second, twice as many at 10.
    pub frames: u32,
    /// How often frames are painted.
    pub schedule: Schedule,
}

/// A part of the bench: measures as planned, prints its report and returns its figures.
pub type Section = fn(Plan, &mut dyn Write) -> io::Result<Vec<Figure>>;

/// Every section, in the order printed. A new measurement adds its module and one line here.
pub const SECTIONS: &[Section] = &[super::frame_section];

/// The sections printed after [`SECTIONS`] by every run but a plain `bench --live`, whose
/// process CPU is measured around the command and must not hold them.
pub const OUTSIDE_LIVE: &[Section] = &[super::parts::section];

/// How many times `--check` measures; a time is judged by the smallest.
pub const MEASUREMENTS: u32 = 3;

/// Lowers each time in `best` to that of the same key and scenario in `again`, if smaller.
/// Everything else keeps the first run's value: bytes and cells are the same every run.
pub fn keep_smallest_times(best: &mut [Figure], again: &[Figure]) {
    for figure in best.iter_mut().filter(|f| f.unit.is_time()) {
        let same = |f: &&Figure| f.key == figure.key && f.scenario == figure.scenario;
        if let Some(other) = again.iter().find(same) {
            figure.value = figure.value.min(other.value);
        }
    }
}

/// A budget in words: `under 3000 us`, `at most 10.00%`.
fn limit(budget: &Budget) -> String {
    let word = if budget.at_limit { "at most" } else { "under" };
    format!("{word} {}", budget.unit.show(budget.limit))
}

/// Writes one line per figure (`ok`, `over` or `recorded`) and one per budget that has no
/// figure (`not measured`). Returns true when any line says `over`.
pub fn write_verdicts(figures: &[Figure], out: &mut dyn Write) -> io::Result<bool> {
    let mut over = false;
    for figure in figures {
        let (word, budget) = verdict(figure);
        over |= word == "over";
        writeln!(
            out,
            "{word} · {} · {} · {} · {}",
            figure.key,
            figure.scenario,
            figure.unit.show(figure.value),
            budget.map_or_else(|| "no limit".to_string(), limit),
        )?;
    }
    for budget in unmeasured(figures) {
        writeln!(out, "not measured · {} · {}", budget.key, limit(budget))?;
    }
    Ok(over)
}

/// Every budget a figure can be judged against.
fn budgets() -> impl Iterator<Item = &'static Budget> {
    ALL.iter().chain(&DECIDED)
}

/// `ok`, `over` or `recorded`, with the budget the figure is judged against, if any.
fn verdict(figure: &Figure) -> (&'static str, Option<&'static Budget>) {
    let budget = budgets().find(|b| Some(b.key) == figure.budget);
    let word = match budget {
        Some(b) if b.holds(figure.value) => "ok",
        Some(_) => "over",
        None => "recorded",
    };
    (word, budget)
}

/// The budgets no figure is judged against.
fn unmeasured(figures: &[Figure]) -> impl Iterator<Item = &'static Budget> {
    budgets().filter(|b| !figures.iter().any(|f| f.budget == Some(b.key)))
}

/// Writes one JSON object on a line: `figures`, each with its `key`, `scenario`, `value`,
/// `unit`, `limit` (the budget in words, or null) and `verdict`, and `not_measured`, the keys
/// of the budgets that have no figure. Window sizes the live bench did not measure, if any, are
/// in `sizes_not_measured`. Returns true when any verdict is `over`.
pub fn write_json(figures: &[Figure], sizes: &[String], out: &mut dyn Write) -> io::Result<bool> {
    let mut over = false;
    write!(out, "{{\"figures\":[")?;
    for (i, figure) in figures.iter().enumerate() {
        let (word, budget) = verdict(figure);
        over |= word == "over";
        write!(
            out,
            "{}{{\"key\":{},\"scenario\":{},\"value\":{},\"unit\":{},\"limit\":{},\"verdict\":{}}}",
            if i == 0 { "" } else { "," },
            quote(figure.key),
            quote(&figure.scenario),
            figure.value,
            quote(figure.unit.name()),
            budget.map_or_else(|| "null".to_string(), |b| quote(&limit(b))),
            quote(word),
        )?;
    }
    let missing: Vec<String> = unmeasured(figures).map(|b| quote(b.key)).collect();
    write!(out, "],\"not_measured\":[{}]", missing.join(","))?;
    if !sizes.is_empty() {
        let sizes: Vec<String> = sizes.iter().map(|s| quote(s)).collect();
        write!(out, ",\"sizes_not_measured\":[{}]", sizes.join(","))?;
    }
    writeln!(out, "}}")?;
    Ok(over)
}

#[cfg(test)]
mod tests;
