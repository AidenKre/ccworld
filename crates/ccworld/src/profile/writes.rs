//! How long the writes to the terminal took. A frame's time ends when it is handed to the
//! thread that writes it (docs/decisions/0190), so these are figures of their own, counted
//! beside the frames and never added to them.
//!
//! Must not know: who writes, what the bytes are, or files.

use std::sync::atomic::{AtomicU64, Ordering};

use super::hist::{BUCKETS, Hist, bucket};
use super::line::Line;

/// The shared counters of the writes. The writer thread adds, the sampler takes.
pub struct WriteCounters {
    /// Microseconds of the writes since the last take.
    sum: AtomicU64,
    /// The longest write since the last take.
    max: AtomicU64,
    /// Writes by bucket of their time since the last take.
    buckets: Vec<AtomicU64>,
}

/// The writes of one interval.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteTimes {
    /// Microseconds of all of them added up.
    pub sum: u64,
    /// The longest, in microseconds.
    pub max: u64,
    /// The writes by bucket of microseconds, as `hist::bucket` counts them.
    pub buckets: Vec<(usize, u64)>,
}

impl WriteCounters {
    /// Counters with no write.
    pub fn new() -> WriteCounters {
        WriteCounters {
            sum: AtomicU64::new(0),
            max: AtomicU64::new(0),
            buckets: (0..BUCKETS).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    /// Counts one write of `us` microseconds.
    pub fn record(&self, us: u64) {
        let relaxed = Ordering::Relaxed;
        self.sum.fetch_add(us, relaxed);
        self.max.fetch_max(us, relaxed);
        self.buckets[bucket(us)].fetch_add(1, relaxed);
    }

    /// The writes since the last call, and starts over.
    pub fn take(&self) -> WriteTimes {
        let relaxed = Ordering::Relaxed;
        WriteTimes {
            sum: self.sum.swap(0, relaxed),
            max: self.max.swap(0, relaxed),
            buckets: self
                .buckets
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.swap(0, relaxed)))
                .filter(|(_, n)| *n > 0)
                .collect(),
        }
    }

    /// Heap bytes held, and the most an interval's [`WriteTimes`] can hold.
    pub fn heap_bytes(&self) -> usize {
        self.buckets.len()
            * (std::mem::size_of::<AtomicU64>() + std::mem::size_of::<(usize, u64)>())
    }
}

/// The writes of a run so far.
pub struct WriteStats {
    /// Writes counted.
    count: u64,
    /// Microseconds of all of them.
    sum: u64,
    /// Writes by time.
    hist: Hist,
}

impl WriteStats {
    /// A run with no write yet.
    pub fn new() -> WriteStats {
        WriteStats {
            count: 0,
            sum: 0,
            hist: Hist::new(),
        }
    }

    /// Adds the writes of one interval.
    pub fn add(&mut self, times: &WriteTimes) {
        for (bucket, n) in &times.buckets {
            self.count = self.count.saturating_add(*n);
            self.hist.add_many(*bucket, *n, times.max);
        }
        self.sum = self.sum.saturating_add(times.sum);
    }

    /// Bytes the histogram holds.
    pub fn bytes(&self) -> usize {
        self.hist.bytes()
    }

    /// Adds the figures of the writes to a summary line. A run with none says so with a count
    /// of 0, which tells it from a run that did not time them.
    pub fn members(&self, line: Line) -> Line {
        line.num("writes", self.count)
            .num(
                "write_mean_us",
                self.sum.checked_div(self.count).unwrap_or(0),
            )
            .num("write_p99_us", self.hist.percentile(99))
            .num("write_max_us", self.hist.max())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_of(stats: &WriteStats) -> String {
        stats.members(Line::new("summary")).done()
    }

    #[test]
    fn a_take_returns_the_writes_and_starts_over() {
        let c = WriteCounters::new();
        c.record(100);
        c.record(300);
        let got = c.take();
        assert_eq!((got.sum, got.max), (400, 300));
        assert_eq!(got.buckets, vec![(bucket(100), 1), (bucket(300), 1)]);
        assert_eq!(c.take(), WriteTimes::default());
    }

    #[test]
    fn a_summary_carries_the_count_mean_p99_and_max_of_every_interval() {
        let c = WriteCounters::new();
        let mut stats = WriteStats::new();
        assert_eq!(
            line_of(&stats),
            r#"{"kind":"summary","writes":0,"write_mean_us":0,"write_p99_us":0,"write_max_us":0}"#
        );
        for us in [2, 4] {
            c.record(us);
        }
        stats.add(&c.take());
        c.record(6);
        stats.add(&c.take());
        assert_eq!(
            line_of(&stats),
            r#"{"kind":"summary","writes":3,"write_mean_us":4,"write_p99_us":6,"write_max_us":6}"#
        );
    }
}
