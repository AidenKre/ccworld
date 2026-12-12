//! The bench at four window sizes: the full fleet painted at each, with the time to build the
//! scene and the memory the process holds once it has.
//!
//! Must not know: terminal bytes beyond their count.

use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use super::figure::{Figure, Unit};
use super::scenario::Scenario;
use super::schedule::{Cost, Schedule};
use super::snow;
use super::{Profile, STARTUP_FRAMES, Stats, measure_at, split_startup, stats, time_us};
use crate::sys;
use crate::world::geo::View;
use crate::world::scene::Scene;
use crate::world::snowfall::Snow;

/// The window sizes, in cells, in rising order: the smallest the harbour fills, two between
/// and the largest the budgets are held at. Rising, so the memory read after each is the peak
/// so far.
pub const SIZES: [(u16, u16); 4] = [(136, 40), (204, 60), (272, 80), (408, 120)];

/// What one window size measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SizeReport {
    /// Window width in cells.
    pub cols: u16,
    /// Window height in cells.
    pub rows: u16,
    /// Microseconds to build the scene of the window.
    pub scene_us: u64,
    /// Compose + diff time per recorded frame, in microseconds.
    pub frame_us: Stats,
    /// Cells written per recorded frame.
    pub changed_cells: Stats,
    /// Bytes written per recorded frame.
    pub bytes: Stats,
    /// Resident memory of the process after the size, in kilobytes; 0 if it cannot be read.
    pub rss_kb: u64,
    /// The recorded frames' cost per period and per second.
    pub cost: Cost,
}

impl SizeReport {
    /// The mean share of the window's cells written per frame, in tenths of a percent.
    pub fn share_permille(&self) -> u64 {
        self.changed_cells.mean * 1000 / self.window()
    }

    /// The window's cells.
    fn window(&self) -> u64 {
        u64::from(self.cols) * u64::from(self.rows)
    }

    /// What its figures and lines call the size.
    fn scenario(&self) -> String {
        format!("size {}x{}", self.cols, self.rows)
    }

    /// Writes the size's line per period and line per second.
    pub fn write_cost(&self, out: &mut dyn Write) -> io::Result<()> {
        self.cost.write(&self.scenario(), self.window(), out)
    }

    /// The figures of the size: its cost on the schedule, scene build time and memory.
    pub fn figures(&self) -> Vec<Figure> {
        let scenario = self.scenario();
        let mut figures = self.cost.figures(&scenario, self.window());
        // The harbour of a size carries the default snow.
        snow::judge(Snow::Normal, &mut figures);
        for (key, value, unit) in [
            ("scene_us", self.scene_us, Unit::Us),
            ("rss_kb", self.rss_kb, Unit::Kb),
        ] {
            figures.push(Figure::recorded(key, &scenario, value, unit));
        }
        figures
    }
}

/// The kilobytes after `key` in the text of `/proc/self/status`, if there.
fn status_kb(text: &str, key: &str) -> Option<u64> {
    let rest = text.lines().find_map(|l| l.strip_prefix(key))?;
    rest.trim_start_matches(':')
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()
}

/// The most the kernel's status file may hold: a few kilobytes.
const STATUS_MAX: u64 = 64 << 10;
/// How long `ps` has to answer.
const PS_DEADLINE: Duration = Duration::from_secs(2);

/// Peak resident memory of this process in kilobytes: the kernel's high-water mark where
/// there is one (Linux), the current size from `ps` otherwise (macOS keeps no cheap peak, and
/// the sizes rise, so the current size is near it); 0 when neither can be read.
pub fn peak_rss_kb() -> u64 {
    let status = sys::read_capped(Path::new("/proc/self/status"), STATUS_MAX).ok();
    if let Some(kb) = status.flatten().and_then(|t| status_kb(&t, "VmHWM")) {
        return kb;
    }
    let pid = std::process::id().to_string();
    let args = ["-o", "rss=", "-p", &pid];
    sys::run_with_deadline("/bin/ps", &args, None, PS_DEADLINE)
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// Measures the full fleet at `cols` x `rows` on `schedule`: `frames` recorded ticks after the
/// start-up ones, and the scene build time and memory.
pub fn measure_size(frames: u32, cols: u16, rows: u16, schedule: Schedule) -> SizeReport {
    let scene_us = time_us(|| drop(Scene::for_view(View::sized(cols, rows))));
    let ticks = STARTUP_FRAMES + frames;
    let full = Scenario::of(Profile::Full, cols, rows, schedule);
    let all = measure_at(ticks, full);
    let (_, recorded) = split_startup(&all, schedule);
    let series = |pick: fn(&(u64, u64, u64)) -> u64| {
        stats(&mut recorded.iter().map(pick).collect::<Vec<_>>())
    };
    SizeReport {
        cols,
        rows,
        scene_us,
        frame_us: series(|s| s.0),
        changed_cells: series(|s| s.1),
        bytes: series(|s| s.2),
        rss_kb: peak_rss_kb(),
        cost: Cost::of(schedule, recorded),
    }
}

/// Measures every size of [`SIZES`], smallest first.
pub fn measure_sizes(frames: u32, schedule: Schedule) -> Vec<SizeReport> {
    SIZES
        .iter()
        .map(|&(cols, rows)| measure_size(frames, cols, rows, schedule))
        .collect()
}

/// Writes one line per report, each starting with `size` and the window's cells.
pub fn write_sizes(reports: &[SizeReport], out: &mut dyn Write) -> io::Result<()> {
    for r in reports {
        let share = r.share_permille();
        writeln!(
            out,
            "size {}x{} · scene µs {} · frame µs {}/{} · changed cells {}/{} ({}.{}%) · bytes {}/{}/{} · rss KB {}",
            r.cols,
            r.rows,
            r.scene_us,
            r.frame_us.mean,
            r.frame_us.p99,
            r.changed_cells.mean,
            r.changed_cells.p95,
            share / 10,
            share % 10,
            r.bytes.mean,
            r.bytes.p95,
            r.bytes.max,
            r.rss_kb,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
