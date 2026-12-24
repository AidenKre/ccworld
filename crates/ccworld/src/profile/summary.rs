//! What a run adds up to: the figures of the `summary` line, kept in bounded memory so a run of
//! weeks costs no more than a run of minutes.
//!
//! The profiler's own time and the debug log's are carried beside the process's, over the same
//! stretch, so a report can print the figures as measured and again without them.
//!
//! Must not know: files, threads or the clock.

use super::counters::{Interval, PHASES};
use super::hist::Hist;
use super::line::Line;
use super::writes::WriteStats;

/// Percent of one core is kept times 100, so 1.25% is 125.
pub const PCT_SCALE: u64 = 10_000;

/// The names of each phase's mean in a line, in the order the phases are timed. `present` ends
/// when the frame is handed to the thread that writes it, so no phase, and no frame time,
/// includes the write to the terminal (docs/decisions/0190).
pub const MEAN: [&str; PHASES] = [
    "poll_mean_us",
    "notify_mean_us",
    "compose_mean_us",
    "present_mean_us",
];
/// The names of each phase's longest time in a line.
pub const MAX: [&str; PHASES] = [
    "poll_max_us",
    "notify_max_us",
    "compose_max_us",
    "present_max_us",
];

/// What the sampler and the log have spent since the run began, in microseconds. The
/// sampler's are wall-clock times, an upper bound of its CPU time; the log's are its writer
/// thread's busy time as the log measures it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accounts {
    /// All the sampler's own work in wall-clock time: samples, file writes and `ps`, the
    /// wait for a child included.
    pub sampler: u64,
    /// The part of it spent in the call that runs `ps`, in wall-clock time. The child's CPU
    /// time is not the process's, and the process's own CPU cost of the call (fork, exec, the
    /// pipe's reader thread, the polling) is not measured apart from it.
    pub ps: u64,
    /// What the debug log's writer thread was busy; 0 while there is no log.
    pub log: u64,
}

/// One reading of the process, with what the profiler had spent when it was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// When it was taken, microseconds since the run began.
    pub at_us: u64,
    /// The process's CPU time then.
    pub cpu_us: u64,
    /// The profiler's and the log's time then.
    pub accounts: Accounts,
}

/// The CPU use between two readings as percent of one core times 100; `None` when no time
/// passed or the CPU time went backwards.
pub fn cpu_pct_x100(before: &Mark, now: &Mark) -> Option<u64> {
    let wall = now.at_us.checked_sub(before.at_us).filter(|w| *w > 0)?;
    let cpu = now.cpu_us.checked_sub(before.cpu_us)?;
    let pct = u128::from(cpu) * u128::from(PCT_SCALE) / u128::from(wall);
    Some(u64::try_from(pct).unwrap_or(u64::MAX))
}

/// `part` of `whole` as percent of one core times 100, 0 when no time passed.
fn share(part: u64, whole: u64) -> u64 {
    if whole == 0 {
        return 0;
    }
    let pct = u128::from(part) * u128::from(PCT_SCALE) / u128::from(whole);
    u64::try_from(pct).unwrap_or(u64::MAX)
}

/// `sum / n`, or 0 for none.
fn mean(sum: u64, n: u64) -> u64 {
    sum.checked_div(n).unwrap_or(0)
}

/// Whether a run is going on and, if not, how it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// A rolling summary: the run goes on.
    Running,
    /// The profiler was stopped, as when the app quits.
    Quit,
    /// The sampler panicked and wrote the summary from what it held, so the run's figures are
    /// not lost with it.
    Panic,
}

impl Ending {
    /// The word the last summary carries as `ended`; none for a rolling summary.
    fn word(self) -> Option<&'static str> {
        match self {
            Ending::Running => None,
            Ending::Quit => Some("quit"),
            Ending::Panic => Some("panic"),
        }
    }
}

/// What a summary line says about the moment it is made.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// Microseconds since the run began.
    pub at_us: u64,
    /// Whether this is the run's last summary, and how the run ended.
    pub ending: Ending,
    /// What the profiler and the log have spent so far.
    pub spent: Accounts,
    /// Whether a debug log is running, so its figure is written even while it is zero.
    pub log_on: bool,
    /// Bytes the profiler's own buffers hold.
    pub own_bytes: usize,
    /// Seconds between two readings of the process, as the run was set up to take them.
    pub cpu_window_s: u64,
}

/// A run so far.
pub struct Stats {
    /// Sample lines written.
    samples: u64,
    /// Frames drawn.
    frames: u64,
    /// Bytes written to the terminal.
    bytes: u64,
    /// Cells drawn again.
    cells: u64,
    /// Microseconds in each phase, all frames added up.
    phase_sum: [u64; PHASES],
    /// The longest each phase took.
    phase_max: [u64; PHASES],
    /// Microseconds in all frames.
    frame_us: u64,
    /// Frames by time.
    frame_hist: Hist,
    /// Readings of the process.
    readings: u64,
    /// CPU use between consecutive readings.
    cpu_hist: Hist,
    /// Resident memory of every reading added up.
    rss_sum: u128,
    /// The most resident memory seen.
    rss_peak: u64,
    /// The reading that begins the stretch the CPU figures cover.
    first: Option<Mark>,
    /// The latest reading.
    last: Option<Mark>,
    /// The writes to the terminal.
    writes: WriteStats,
}

impl Stats {
    /// A run that has not begun.
    pub fn new() -> Stats {
        Stats {
            samples: 0,
            frames: 0,
            bytes: 0,
            cells: 0,
            phase_sum: [0; PHASES],
            phase_max: [0; PHASES],
            frame_us: 0,
            frame_hist: Hist::new(),
            readings: 0,
            cpu_hist: Hist::new(),
            rss_sum: 0,
            rss_peak: 0,
            first: None,
            last: None,
            writes: WriteStats::new(),
        }
    }

    /// Adds what the frame loop did in one interval.
    pub fn interval(&mut self, iv: &Interval) {
        self.samples += 1;
        self.frames = self.frames.saturating_add(iv.frames);
        self.bytes = self.bytes.saturating_add(iv.bytes);
        self.cells = self.cells.saturating_add(iv.cells);
        for i in 0..PHASES {
            self.phase_sum[i] = self.phase_sum[i].saturating_add(iv.phase_sum[i]);
            self.phase_max[i] = self.phase_max[i].max(iv.phase_max[i]);
        }
        self.frame_us = self.frame_us.saturating_add(iv.phase_sum.iter().sum());
        for (bucket, n) in &iv.frame_buckets {
            self.frame_hist.add_many(*bucket, *n, iv.frame_max);
        }
        self.writes.add(&iv.writes);
    }

    /// Adds a reading and the CPU use since the one before, if that could be told. A reading
    /// whose CPU time is lower than the last one's starts the stretch over.
    pub fn reading(&mut self, mark: Mark, pct_x100: Option<u64>, rss: u64) {
        self.readings += 1;
        self.rss_sum += u128::from(rss);
        self.rss_peak = self.rss_peak.max(rss);
        if let Some(pct) = pct_x100 {
            self.cpu_hist.add(pct);
        }
        if self.last.is_some_and(|last| mark.cpu_us < last.cpu_us) {
            self.first = None;
        }
        self.first.get_or_insert(mark);
        self.last = Some(mark);
    }

    /// Bytes the figures hold.
    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Stats>()
            + self.frame_hist.bytes()
            + self.cpu_hist.bytes()
            + self.writes.bytes()
    }

    /// The `summary` line.
    pub fn line(&self, now: &Moment) -> String {
        let frames = self.frames;
        let mut line = Line::new("summary").flag("final", now.ending != Ending::Running);
        if let Some(word) = now.ending.word() {
            line = line.word("ended", word);
        }
        line = line
            .num("t_ms", now.at_us / 1000)
            .num("samples", self.samples)
            .num("frames", frames)
            .num("frame_mean_us", mean(self.frame_us, frames))
            .num("frame_p99_us", self.frame_hist.percentile(99))
            .num("frame_max_us", self.frame_hist.max());
        for i in 0..PHASES {
            line = line
                .num(MEAN[i], mean(self.phase_sum[i], frames))
                .num(MAX[i], self.phase_max[i]);
        }
        line = line
            .num("bytes", self.bytes)
            .num("bytes_per_frame", mean(self.bytes, frames))
            .num("cells", self.cells)
            .num("readings", self.readings);
        line = self.writes.members(line);
        line = self.process(line, now.cpu_window_s);
        line = line
            .num("self_wall_us", now.spent.sampler)
            .num("self_ps_wall_us", now.spent.ps)
            .num("self_rss_est", now.own_bytes as u64);
        if now.log_on {
            line = line.num("log_busy_us", now.spent.log);
        }
        line.done()
    }

    /// Adds the process's figures: memory from every reading, CPU over the stretch between the
    /// first and the last, as measured and less what the profiler and the log are known to
    /// have spent.
    ///
    /// `cpu_p95_pct_x100` and `cpu_max_pct_x100` are percentiles and the maximum of CPU use
    /// averaged over a window of `cpu_window_s` seconds, not of any one second: a spike
    /// shorter than the window is spread over it. `cpu_mean_pct_x100` has no such limit.
    ///
    /// `cpu_net_pct_x100` takes the sampler's wall-clock time outside its `ps` call and the
    /// log's busy time out of the CPU time. The wall time is at least the CPU time it stands
    /// for, which makes the figure lower than the process without the profiler, and the CPU
    /// the `ps` call itself costs the process is taken out of nothing, which makes it higher;
    /// it is an estimate with no bound in either direction, and the mean and the sampler's
    /// share are the figures to quote. `self_wall_pct_x100` adds the `ps` call's wall time,
    /// so it is an upper bound of what the profiler's own thread used and says nothing of
    /// the child's CPU.
    fn process(&self, line: Line, window_s: u64) -> Line {
        let line = line
            .opt(
                "rss_mean",
                (self.readings > 0).then(|| {
                    u64::try_from(self.rss_sum / u128::from(self.readings)).unwrap_or(u64::MAX)
                }),
            )
            .opt("rss_peak", (self.readings > 0).then_some(self.rss_peak));
        let (Some(first), Some(last)) = (self.first, self.last) else {
            return line;
        };
        let span = last.at_us.saturating_sub(first.at_us);
        if span == 0 {
            return line;
        }
        let cpu = last.cpu_us.saturating_sub(first.cpu_us);
        let own = |a: &Accounts| a.sampler.saturating_sub(a.ps);
        let self_in = own(&last.accounts).saturating_sub(own(&first.accounts));
        let ps = last.accounts.ps.saturating_sub(first.accounts.ps);
        let log = last.accounts.log.saturating_sub(first.accounts.log);
        let net = cpu.saturating_sub(self_in).saturating_sub(log);
        line.num("span_us", span)
            .num("cpu_us", cpu)
            .num("cpu_mean_pct_x100", share(cpu, span))
            .num("cpu_window_s", window_s)
            .num("cpu_p95_pct_x100", self.cpu_hist.percentile(95))
            .num("cpu_max_pct_x100", self.cpu_hist.max())
            .num("span_self_wall_us", self_in)
            .num("span_ps_wall_us", ps)
            .num("span_log_us", log)
            .num("cpu_net_pct_x100", share(net, span))
            .num(
                "self_wall_pct_x100",
                share(self_in.saturating_add(ps), span),
            )
    }
}
