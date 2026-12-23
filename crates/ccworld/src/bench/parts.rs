//! Where a frame's time goes: sets the composer's marks, reads the clock at each and prints a
//! table of the parts. It is a marked run of its own, so the frame times the budgets judge
//! stay those of the unmarked run (docs/decisions/0106).
//!
//! Must not know: how a part is painted, or what a budget is.

use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;
use std::time::Instant;

use ccworld_term::Frame;
use ccworld_term::diff::diff;

use super::figure::{Figure, Plan, Unit};
use super::scenario::{self, Scenario};
use super::{CAPS, COLS, Profile, ROWS, STARTUP_FRAMES, each_input};
use crate::ui::compose::Composer;
use crate::world::mark::{Mark, Marks, Part};

#[cfg(test)]
mod tests;

/// Nanoseconds since some fixed moment.
type Clock = Box<dyn FnMut() -> u64>;

/// What the table calls each part and its figure, in the order of [`Part`].
const NAMES: [(&str, &str); 10] = [
    ("sky and sea", "part_sea_us"),
    ("base rebuild", "part_base_us"),
    ("base copy", "part_copy_us"),
    ("fleet", "part_fleet_us"),
    ("spotlight and lamp", "part_light_us"),
    ("snowfall", "part_snow_us"),
    ("labels and shading", "part_labels_us"),
    ("encoding", "part_encode_us"),
    ("text overlay", "part_overlay_us"),
    ("diff", "part_diff_us"),
];

/// The nanoseconds a run of frames spent, in all and in each part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spent {
    /// Frames counted.
    frames: u64,
    /// Time in each part, in the order of [`Part`].
    parts: [u64; 10],
    /// Compose + diff time.
    total: u64,
}

/// One line of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    /// What the table calls it.
    name: &'static str,
    /// The key of its figure.
    key: &'static str,
    /// Mean time a frame, in nanoseconds.
    ns: u64,
    /// Share of the frame time, in hundredths of a percent.
    share: u64,
}

impl Spent {
    /// A row for each part, then `other`: the time in none of them. Its share is what the
    /// others leave of 100%, so the shares add up to it exactly.
    fn rows(&self) -> Vec<Row> {
        let frames = self.frames.max(1);
        let share = |ns: u64| ns * 10_000 / self.total.max(1);
        let mut rows: Vec<Row> = NAMES
            .iter()
            .zip(self.parts)
            .map(|(&(name, key), ns)| Row {
                name,
                key,
                ns: ns / frames,
                share: share(ns),
            })
            .collect();
        let inside: u64 = self.parts.iter().sum();
        let shared: u64 = rows.iter().map(|r| r.share).sum();
        rows.push(Row {
            name: "other",
            key: "part_other_us",
            ns: self.total.saturating_sub(inside) / frames,
            share: 10_000_u64.saturating_sub(shared),
        });
        rows
    }

    /// Writes the table of `scenario`.
    fn write(&self, scenario: &str, out: &mut dyn Write) -> io::Result<()> {
        writeln!(out, "parts · {scenario} · mean µs a frame · share")?;
        for row in self.rows() {
            writeln!(
                out,
                "  {:<18} {:>7}.{} {:>4}.{:02}%",
                row.name,
                row.ns / 1000,
                row.ns % 1000 / 100,
                row.share / 100,
                row.share % 100,
            )?;
        }
        Ok(())
    }

    /// A recorded figure for each row of the table.
    fn figures(&self, scenario: &str) -> Vec<Figure> {
        self.rows()
            .iter()
            .map(|r| Figure::recorded(r.key, scenario, r.ns / 1000, Unit::Us))
            .collect()
    }
}

/// Adds the time between one mark and the next to the part the mark names.
struct Tally {
    /// Read once at the start of a frame and once at each mark of a part that ran.
    clock: Clock,
    /// When the frame being timed began.
    began: u64,
    /// The last reading.
    last: u64,
    /// What has been added up.
    spent: Spent,
}

impl Tally {
    fn begin(&mut self) {
        self.last = (self.clock)();
        self.began = self.last;
    }

    /// The nanoseconds since the last reading.
    fn lap(&mut self) -> u64 {
        let now = (self.clock)();
        let lap = now.saturating_sub(self.last);
        self.last = now;
        lap
    }

    fn mark(&mut self, mark: Mark) {
        match mark {
            Mark::Ran(part) | Mark::Ahead(part) => {
                let lap = self.lap();
                self.spent.parts[part as usize] += lap;
            }
            Mark::Skipped(_) => {}
        }
    }

    /// Counts the frame, up to the last reading.
    fn end(&mut self) {
        self.spent.frames += 1;
        self.spent.total += self.last - self.began;
    }
}

/// Composes and diffs `ticks` ticks of `scenario` with marks set, and adds up what `clock` says
/// of the frames after the first `warmup` ticks.
fn measure(warmup: u32, ticks: u32, scenario: Scenario, clock: Clock) -> Spent {
    let tally = Rc::new(RefCell::new(Tally {
        clock,
        began: 0,
        last: 0,
        spent: Spent::default(),
    }));
    let marked = Rc::clone(&tally);
    let mut composer = Composer::new();
    composer.set_snow(scenario.snow);
    composer.set_pictures(true);
    composer.set_marks(Marks::new(move |mark| marked.borrow_mut().mark(mark)));
    let first = warmup * scenario.schedule.frames_per_period();
    let mut prev: Option<Frame> = None;
    let mut out = Vec::new();
    each_input(ticks, scenario, |i, input| {
        if i == first {
            tally.borrow_mut().spent = Spent::default();
        }
        out.clear();
        tally.borrow_mut().begin();
        let frame = composer.compose(input, scenario.cols, scenario.rows);
        // Freeing what compose built is no part's time: it goes to `other`.
        tally.borrow_mut().lap();
        diff(prev.as_ref(), &frame, CAPS, &mut out);
        let mut tally = tally.borrow_mut();
        tally.mark(Mark::Ran(Part::Diff));
        tally.end();
        prev = Some(frame);
    });
    tally.borrow().spent
}

/// The machine's monotonic clock.
fn monotonic() -> Clock {
    let start = Instant::now();
    Box::new(move || u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX))
}

/// Measures the parts of `scenario` over `frames` recorded ticks, writes their table under
/// `name` and returns its figures.
fn report(
    name: &str,
    scenario: Scenario,
    frames: u32,
    out: &mut dyn Write,
) -> io::Result<Vec<Figure>> {
    let ticks = STARTUP_FRAMES + frames;
    let spent = measure(STARTUP_FRAMES, ticks, scenario, monotonic());
    spent.write(name, out)?;
    Ok(spent.figures(name))
}

/// The bench section of the parts: the basic and the full fleet at 272 x 80.
pub fn section(plan: Plan, out: &mut dyn Write) -> io::Result<Vec<Figure>> {
    let mut figures = Vec::new();
    for (name, profile) in [
        ("basic 272x80", Profile::Basic),
        ("full 272x80", Profile::Full),
    ] {
        let scenario = Scenario::of(profile, COLS, ROWS, plan.schedule);
        figures.extend(report(name, scenario, plan.frames, out)?);
    }
    Ok(figures)
}

/// A row of the matrix: what [`scenario::run`] measures, then the parts of the same scenario.
pub fn row(scenario: Scenario, frames: u32, out: &mut dyn Write) -> io::Result<Vec<Figure>> {
    let mut figures = scenario::run(scenario, frames, out)?;
    figures.extend(report(&scenario.name(), scenario, frames, out)?);
    Ok(figures)
}
