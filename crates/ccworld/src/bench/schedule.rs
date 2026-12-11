//! When the bench paints its frames, 5 or 10 a second, and what the frames cost per 200 ms
//! period (a tick and any frame before the next one) and per second (docs/decisions/0104).
//!
//! Must not know: how a frame is painted, or the clock.

use std::io::{self, Write};

use super::figure::{self, Figure, Unit};
use super::{STEP_MS, Sample, Stats, stats, tick_times};

/// How often the bench paints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Schedule {
    /// One frame a tick.
    #[default]
    Fps5,
    /// One frame a tick and one halfway to the next.
    Fps10,
}

impl Schedule {
    /// The schedule of `fps` frames a second; only 5 and 10 are schedules.
    pub fn of_fps(fps: u32) -> Option<Schedule> {
        match fps {
            5 => Some(Schedule::Fps5),
            10 => Some(Schedule::Fps10),
            _ => None,
        }
    }

    /// Frames in a period.
    pub fn frames_per_period(self) -> u32 {
        match self {
            Schedule::Fps5 => 1,
            Schedule::Fps10 => 2,
        }
    }

    /// Frames in a second.
    pub fn fps(self) -> u64 {
        u64::from(self.frames_per_period()) * 1000 / STEP_MS
    }

    /// Animation clock and wall clock, in milliseconds, of frame `i`.
    pub fn instant(self, i: u32) -> (u64, u64) {
        let n = self.frames_per_period();
        let (t_ms, now_ms) = tick_times(i / n);
        let after = u64::from(i % n) * STEP_MS / u64::from(n);
        (t_ms + after, now_ms + after)
    }

    /// Each period's sums over its frames; a last period short of frames sums those it has.
    pub(super) fn periods(self, samples: &[Sample]) -> Vec<Sample> {
        samples
            .chunks(self.frames_per_period() as usize)
            .map(sum)
            .collect()
    }
}

/// The sums of the times, cells and bytes of `samples`.
fn sum(samples: &[Sample]) -> Sample {
    samples
        .iter()
        .fold((0, 0, 0), |a, s| (a.0 + s.0, a.1 + s.1, a.2 + s.2))
}

/// What a run of frames cost on its schedule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// Compose + diff time per period, in microseconds.
    pub period_us: Stats,
    /// Cells written per period.
    pub period_cells: Stats,
    /// Bytes written per period.
    pub period_bytes: Stats,
    /// 99th percentile of the compose + diff time of single frames, in microseconds.
    pub frame_p99_us: u64,
    /// Compose + diff time per second of the time covered, in microseconds.
    pub second_us: u64,
    /// Cells written per second of the time covered.
    pub second_cells: u64,
    /// Bytes written per second of the time covered.
    pub second_bytes: u64,
    /// Frames a second.
    pub fps: u64,
    /// Cells written by all the frames.
    pub cells: u64,
    /// Periods the frames fill, a last short one included.
    pub periods: u64,
    /// Frames measured.
    pub frames: u64,
}

impl Cost {
    /// The cost of `samples`, one per frame of `schedule`, the first on a tick.
    pub(super) fn of(schedule: Schedule, samples: &[Sample]) -> Cost {
        let periods = schedule.periods(samples);
        let series =
            |pick: fn(&Sample) -> u64| stats(&mut periods.iter().map(pick).collect::<Vec<_>>());
        let total = sum(samples);
        let frames = (samples.len() as u64).max(1);
        let a_second = |all: u64| all * schedule.fps() / frames;
        Cost {
            period_us: series(|s| s.0),
            period_cells: series(|s| s.1),
            period_bytes: series(|s| s.2),
            frame_p99_us: stats(&mut samples.iter().map(|s| s.0).collect::<Vec<_>>()).p99,
            second_us: a_second(total.0),
            second_cells: a_second(total.1),
            second_bytes: a_second(total.2),
            fps: schedule.fps(),
            cells: total.1,
            periods: periods.len() as u64,
            frames: samples.len() as u64,
        }
    }

    /// The mean share of a window of `window` cells changed per period.
    fn period_share(&self, window: u64) -> u64 {
        figure::share_x100(self.cells, self.periods, window)
    }

    /// The share of a window of `window` cells changed per second of the time covered.
    fn second_share(&self, window: u64) -> u64 {
        figure::share_x100(self.cells * self.fps, self.frames, window)
    }

    /// The figures of `scenario` in a window of `window` cells. The budgets stated per frame
    /// are judged on periods, except the p99, which is of single frames. A second is five
    /// periods, so its figures need no budget of their own.
    pub fn figures(&self, scenario: &str, window: u64) -> Vec<Figure> {
        let us = Stats {
            p99: self.frame_p99_us,
            ..self.period_us
        };
        let share = self.period_share(window);
        let mut figures = figure::steady(scenario, share, us, self.period_cells, self.period_bytes);
        let share = self.second_share(window);
        for (key, value, unit) in [
            ("bytes_per_second", self.second_bytes, Unit::Bytes),
            ("cells_per_second", share, Unit::PctX100),
            ("work_us_per_second", self.second_us, Unit::Us),
            ("frames_per_second", self.fps, Unit::Count),
        ] {
            figures.push(Figure::recorded(key, scenario, value, unit));
        }
        figures
    }

    /// Writes the line of the periods and the line of the seconds of `scenario`.
    pub fn write(&self, scenario: &str, window: u64, out: &mut dyn Write) -> io::Result<()> {
        let period = self.period_share(window);
        writeln!(
            out,
            "period · {scenario} · bytes {}/{}/{} · changed cells {} ({}.{:02}%) · work µs {} · single frame µs p99 {}",
            self.period_bytes.mean,
            self.period_bytes.p95,
            self.period_bytes.max,
            self.period_cells.mean,
            period / 100,
            period % 100,
            self.period_us.mean,
            self.frame_p99_us,
        )?;
        let second = self.second_share(window);
        writeln!(
            out,
            "second · {scenario} · bytes {} · changed cells {}.{:02}% · work µs {} · frames {}",
            self.second_bytes,
            second / 100,
            second % 100,
            self.second_us,
            self.fps,
        )
    }
}

#[cfg(test)]
mod tests;
