//! One sample at a time: takes the frame loop's counters, reads the process, writes the line,
//! and writes a rolling summary once a minute. Time and readings come in through [`Env`], so a
//! test drives it with a clock of its own and numbers it chose.
//!
//! The sampler times its own work with the same clock: counters, reading (a `ps` child
//! included), encoding and writing. That time is written in every line and in every summary, so
//! a report can show what the profiler cost. A footprint reading that starts a process is the
//! exception: its time is kept apart (`self_footprint_wall_total_us`), because a report takes
//! the sampler's time off the process's CPU, and a wait for another program is none of that CPU.
//!
//! Those figures are wall-clock time on the sampler's thread (`self_wall_*`), not CPU time:
//! the standard library has no CPU clock and the crate takes no `libc`. Wall time is at least
//! the thread's own CPU time, so each figure is an upper bound of that. It is not the whole
//! cost: while a `ps` runs, the process also spends CPU on the fork and exec, on the thread
//! that reads the pipe and on 5 ms polls. That is inside the `ps` figures, whose wall time says
//! how long the thread waited, and is not measured on its own.
//!
//! Must not know: threads, or where the numbers come from.

use std::io;
use std::path::Path;

use super::counters::{Counters, Interval, PHASES};
use super::files::RunFile;
use super::line::Line;
use super::process::Reading;
use super::summary::{Accounts, Ending, MAX, MEAN, Mark, Moment, Stats, cpu_pct_x100};
use std::sync::Arc;

/// Microseconds between rolling summaries.
pub const SUMMARY_EVERY_US: u64 = 60_000_000;
/// The version of the line formats.
const FORMAT: u64 = 1;

/// What a [`Sampler`] reads the world through.
pub struct Env {
    /// Microseconds on a clock that only goes forward, from any start.
    pub clock: Box<dyn FnMut() -> u64 + Send>,
    /// The process's CPU time and memory now.
    pub read: Box<dyn FnMut() -> Option<Reading> + Send>,
    /// What `read` is, for the run's first line.
    pub source: &'static str,
    /// Samples between readings: a reading that starts a process is not made every second.
    pub read_every: u64,
    /// Whether a reading starts a process, whose time is then the child's and not the
    /// process's own.
    pub read_spawns: bool,
    /// The process's memory footprint, where the machine can say it.
    pub footprint: Option<FootprintSource>,
    /// The debug log's busy nanoseconds so far, while there is a log.
    pub log_busy_ns: Option<Box<dyn Fn() -> u64 + Send>>,
}

/// Where the footprint comes from and how often it is read.
pub struct FootprintSource {
    /// The footprint now, in bytes.
    pub read: Box<dyn FnMut() -> Option<u64> + Send>,
    /// Samples between readings.
    pub every: u64,
    /// Whether a reading starts a process.
    pub spawns: bool,
}

/// Where a run is written and how.
pub struct Plan<'a> {
    /// The directory of run files, which must exist.
    pub dir: &'a Path,
    /// When the run began, in seconds since the epoch.
    pub start_s: u64,
    /// Milliseconds between samples, as the first line says.
    pub interval_ms: u64,
    /// The most bytes a file holds.
    pub max_bytes: u64,
    /// Files kept.
    pub keep: usize,
}

/// The CPU use between two readings, with the length of the window it was averaged over.
#[derive(Clone, Copy)]
struct CpuUse {
    /// Percent of one core times 100.
    pct_x100: u64,
    /// Seconds between the two readings, rounded.
    window_s: u64,
}

/// What a sample read of the process: its CPU and resident memory, and its footprint.
type Readings = (Option<(Reading, Option<CpuUse>)>, Option<u64>);

/// Seconds between two readings when one is made every `read_every` samples `interval_ms`
/// apart: the window a CPU figure is averaged over, 1 for `/proc` and 10 for `ps`.
fn window_s(read_every: u64, interval_ms: u64) -> u64 {
    read_every.max(1).saturating_mul(interval_ms) / 1000
}

/// A run being sampled.
pub struct Sampler {
    /// Where the frame loop's numbers come from.
    counters: Arc<Counters>,
    /// The clock, the process and the log.
    env: Env,
    /// The file.
    file: RunFile,
    /// Milliseconds between samples.
    interval_ms: u64,
    /// The run so far.
    stats: Stats,
    /// Samples taken.
    n: u64,
    /// What the profiler and the log have spent.
    spent: Accounts,
    /// The time of the footprint readings that started a process.
    footprint_us: u64,
    /// What the last cycle's encoding and writing cost, which no line it wrote could carry.
    pending_us: u64,
    /// When the last summary was written.
    summary_at_us: u64,
    /// When the last sample began, the time a summary written after a panic is stamped with.
    last_us: u64,
    /// The last reading with when it was taken, for the CPU use since.
    last_mark: Option<Mark>,
    /// The longest line written, as a measure of the buffer that built it.
    line_bytes: usize,
}

impl Sampler {
    /// Starts a run: makes its file and writes the first line.
    pub fn open(plan: &Plan<'_>, counters: Arc<Counters>, mut env: Env) -> io::Result<Sampler> {
        let footprint_every = env.footprint.as_ref().map(|f| f.every);
        let header = Line::new("run")
            .num("format", FORMAT)
            .word("ccworld", env!("CARGO_PKG_VERSION"))
            .word("build", crate::build::BUILD)
            .num("start_s", plan.start_s)
            .num("interval_ms", plan.interval_ms)
            .num("summary_every_s", SUMMARY_EVERY_US / 1_000_000)
            .word("cpu_source", env.source)
            .num("cpu_every_s", window_s(env.read_every, plan.interval_ms))
            .opt(
                "footprint_every_s",
                footprint_every.map(|every| window_s(every, plan.interval_ms)),
            )
            .flag("debug", env.log_busy_ns.is_some())
            .done();
        let file = RunFile::create(plan.dir, plan.start_s, &header, plan.max_bytes, plan.keep)?;
        let summary_at_us = (env.clock)();
        Ok(Sampler {
            counters,
            env,
            file,
            interval_ms: plan.interval_ms,
            stats: Stats::new(),
            n: 0,
            spent: Accounts::default(),
            footprint_us: 0,
            pending_us: 0,
            summary_at_us,
            last_us: summary_at_us,
            last_mark: None,
            line_bytes: header.len(),
        })
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Takes one sample, and writes the rolling summary if a minute has passed since the last.
    /// A line that cannot be written is lost; the next one is tried.
    pub fn step(&mut self) {
        let t0 = (self.env.clock)();
        self.last_us = t0;
        let iv = self.counters.take();
        let raw = self.read();
        let (footprint, apart_us) = self.read_footprint();
        let work = (self.env.clock)().saturating_sub(t0);
        let cycle_us = work
            .saturating_sub(apart_us)
            .saturating_add(self.pending_us);
        self.spend(cycle_us);
        let reading = raw.map(|r| self.record(t0, r));
        self.sample(t0, &iv, (reading, footprint), cycle_us);
        let now = (self.env.clock)();
        if now.saturating_sub(self.summary_at_us) >= SUMMARY_EVERY_US {
            self.summary_at_us = now;
            let line = self.summary(now, Ending::Running);
            self.write(&line);
        }
        self.pending_us = (self.env.clock)().saturating_sub(t0.saturating_add(work));
    }

    /// Writes a last sample for the frames and writes recorded since the one before, if there
    /// are any, with no reading of the process, and then the last summary, which counts those and
    /// the work of the last cycle too. The time these lines take to write is not counted
    /// anywhere.
    pub fn finish(&mut self) {
        let t0 = (self.env.clock)();
        let iv = self.counters.take();
        let work = (self.env.clock)().saturating_sub(t0);
        let cycle_us = work.saturating_add(self.pending_us);
        self.pending_us = 0;
        self.spend(cycle_us);
        if iv.frames > 0 || !iv.writes.buckets.is_empty() {
            self.sample(t0, &iv, (None, None), cycle_us);
        }
        let line = self.summary(t0, Ending::Quit);
        self.write(&line);
    }

    /// Writes the last summary after a panic in the sampler's thread. It calls nothing of the
    /// [`Env`], whose clock, reading or log may be what panicked, and is stamped with the time
    /// of the last sample that began.
    pub fn finish_after_panic(&mut self) {
        let line = self.summary(self.last_us, Ending::Panic);
        self.write(&line);
    }

    /// Adds a cycle's cost to what the sampler has spent, and brings the log's up to date.
    fn spend(&mut self, cycle_us: u64) {
        self.spent.sampler = self.spent.sampler.saturating_add(cycle_us);
        self.spent.log = self.log_busy_us();
    }

    /// Adds an interval to the figures of the run and writes its line, so that the sample lines
    /// and the summaries agree.
    fn sample(&mut self, at_us: u64, iv: &Interval, read: Readings, cycle_us: u64) {
        self.stats.interval(iv);
        let line = self.sample_line(at_us, iv, read, cycle_us);
        self.write(&line);
        self.n += 1;
    }

    /// Reads the process if this sample is one of those that does, and counts the time a child
    /// took, which is not the process's own.
    fn read(&mut self) -> Option<Reading> {
        if !self.n.is_multiple_of(self.env.read_every.max(1)) {
            return None;
        }
        let started = (self.env.clock)();
        let reading = (self.env.read)();
        if self.env.read_spawns {
            let child = (self.env.clock)().saturating_sub(started);
            self.spent.ps = self.spent.ps.saturating_add(child);
        }
        reading
    }

    /// Reads the footprint if this sample is one of those that does. Returns it with the
    /// time to be kept out of the sampler's own: that of a reading that started a process.
    fn read_footprint(&mut self) -> (Option<u64>, u64) {
        let Some(source) = &mut self.env.footprint else {
            return (None, 0);
        };
        if !self.n.is_multiple_of(source.every.max(1)) {
            return (None, 0);
        }
        let started = (self.env.clock)();
        let bytes = (source.read)();
        if !source.spawns {
            return (bytes, 0);
        }
        let took = (self.env.clock)().saturating_sub(started);
        self.footprint_us = self.footprint_us.saturating_add(took);
        (bytes, took)
    }

    /// Tells the figures of the run about a reading made at `at_us`, with what the profiler
    /// and the log had spent by then. Returns it with the CPU use since the one before.
    fn record(&mut self, at_us: u64, reading: Reading) -> (Reading, Option<CpuUse>) {
        let mark = Mark {
            at_us,
            cpu_us: reading.cpu_us,
            accounts: self.spent,
        };
        let used = self.last_mark.as_ref().and_then(|b| {
            let pct_x100 = cpu_pct_x100(b, &mark)?;
            // The window is the time between the two readings that were made, so a reading
            // that failed in between makes it longer than the interval says.
            let window_us = mark.at_us.saturating_sub(b.at_us);
            Some(CpuUse {
                pct_x100,
                window_s: window_us.saturating_add(500_000) / 1_000_000,
            })
        });
        self.last_mark = Some(mark);
        self.stats
            .reading(mark, used.map(|u| u.pct_x100), reading.rss);
        (reading, used)
    }

    /// The debug log's busy time in microseconds; 0 while there is no log.
    fn log_busy_us(&self) -> u64 {
        self.env.log_busy_ns.as_ref().map_or(0, |ns| ns() / 1000)
    }

    /// The line for one sample.
    fn sample_line(
        &self,
        at_us: u64,
        iv: &Interval,
        (reading, footprint): Readings,
        cycle_us: u64,
    ) -> String {
        let ctx = iv.context;
        let mut line = Line::new("sample").num("t_ms", at_us / 1000);
        if let Some((reading, used)) = reading {
            line = line
                .num("cpu_us", reading.cpu_us)
                .opt("cpu_pct_x100", used.map(|u| u.pct_x100))
                .opt("cpu_window_s", used.map(|u| u.window_s))
                .num("rss", reading.rss);
        }
        line = line.opt("footprint", footprint);
        if self.env.footprint.is_some() {
            line = line.num("self_footprint_wall_total_us", self.footprint_us);
        }
        let frames = iv.frames;
        let frame_us: u64 = iv.phase_sum.iter().sum();
        line = line
            .num("frames", frames)
            .num("hidden_ticks", iv.hidden_ticks)
            .num("bytes", iv.bytes)
            .num("cells", iv.cells)
            .num("frame_mean_us", frame_us.checked_div(frames).unwrap_or(0))
            .num("frame_max_us", iv.frame_max);
        for i in 0..PHASES {
            line = line
                .num(MEAN[i], iv.phase_sum[i].checked_div(frames).unwrap_or(0))
                .num(MAX[i], iv.phase_max[i]);
        }
        line = line
            .num("ships", ctx.ships)
            .flag("keeper", ctx.keeper)
            .num("cols", ctx.cols)
            .num("rows", ctx.rows)
            .num("zoom", ctx.zoom)
            .num("working", ctx.working)
            .num("waiting", ctx.waiting)
            .flag("token_table", iv.token_table)
            .flag("token_worker_busy", iv.token_worker_busy)
            .num("self_wall_us", cycle_us)
            .num("self_wall_total_us", self.spent.sampler)
            .num("self_ps_wall_total_us", self.spent.ps)
            .num("self_rss_est", self.own_bytes() as u64);
        if self.env.log_busy_ns.is_some() {
            line = line.num("log_busy_us", self.spent.log);
        }
        line.done()
    }

    /// The summary line at `at_us`.
    fn summary(&self, at_us: u64, ending: Ending) -> String {
        self.stats.line(&Moment {
            at_us,
            ending,
            spent: self.spent,
            log_on: self.env.log_busy_ns.is_some(),
            own_bytes: self.own_bytes(),
            cpu_window_s: window_s(self.env.read_every, self.interval_ms),
        })
    }

    /// Writes a line, remembering how long it was.
    fn write(&mut self, line: &str) {
        self.line_bytes = self.line_bytes.max(line.len());
        // A line that cannot be written is lost: the profile is not worth stopping the run.
        self.file.append(line).ok();
    }

    /// A high-water estimate of the bytes the profiler's own buffers took from the process, so
    /// that a report can set it against the peak resident memory: its state, the histograms,
    /// the counters with the interval they hand over, the longest line it built (twice: the
    /// text and the file's copy) and what the run file kept or held while thinning. Not
    /// counted: the thread's stack and the small buffers of one reading.
    fn own_bytes(&self) -> usize {
        std::mem::size_of::<Sampler>()
            + self.stats.bytes()
            + self.counters.bytes()
            + 2 * self.line_bytes
            + self.file.held_bytes()
    }
}

#[cfg(test)]
mod tests;
