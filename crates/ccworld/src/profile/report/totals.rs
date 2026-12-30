//! The figures a run's last summary holds exactly, over every second of it, and how they are
//! put together with the runs that have none. Thinning takes readings out of a file but leaves
//! these whole, so the CPU mean and the resident memory come from them wherever a run has them.
//! Runs are combined by the time they stand for.
//!
//! Must not know: files, or how figures are shown.

use super::super::summary::PCT_SCALE;
use super::figures::{Acc, Stats, ratio};

/// What one run's last summary says of the whole run. A summary without these, as one from a
/// run with fewer than two readings or from before they were written, gives none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Totals {
    /// Microseconds between the first and the last reading.
    pub span_us: u64,
    /// CPU time of the process over them.
    pub cpu_us: u64,
    /// The part of it that was the profiler's and the debug log's.
    pub own_us: u64,
    /// Resident memory: the mean of every reading, the most seen and the profiler's estimate
    /// of its own buffers.
    pub rss: Option<(u64, u64, u64)>,
}

/// The CPU and resident memory of all the runs together.
#[derive(Default)]
pub struct Overall {
    /// Milliseconds with a CPU figure, then that time times the mean as measured, the
    /// profiler's part and the mean without it.
    cpu: [u128; 4],
    /// The same for resident memory.
    rss: [u128; 4],
    /// The most resident memory as measured, and without the profiler.
    peak: Option<(u64, u64)>,
    /// Runs whose figures came from their totals.
    pub from_totals: u64,
}

/// Adds the means of `sums`, weighted by `time` and not by the time of the readings behind
/// them, so a run whose readings are few counts for as long as it ran.
fn add_means(into: &mut [u128; 4], sums: [u128; 4], time: u128) {
    let [weight, rest @ ..] = sums;
    if weight == 0 {
        return;
    }
    into[0] = into[0].saturating_add(time);
    for (sum, part) in into[1..].iter_mut().zip(rest) {
        *sum = sum.saturating_add(part.saturating_mul(time) / weight);
    }
}

impl Overall {
    /// Adds one run: its totals if it has them, and what its samples add up to for the
    /// figures it has none of.
    pub fn add(&mut self, totals: Option<Totals>, samples: &Acc) {
        let time = samples.time_ms();
        if let Some(t) = totals {
            self.from_totals += 1;
            let span_ms = u128::from(t.span_us / 1000);
            // Percent times 100 times milliseconds is CPU microseconds times this.
            let per_us = u128::from(PCT_SCALE / 1000);
            let cpu = u128::from(t.cpu_us) * per_us;
            let own = u128::from(t.own_us) * per_us;
            let sums = [cpu, own, cpu - own];
            self.cpu[0] = self.cpu[0].saturating_add(span_ms);
            for (sum, part) in self.cpu[1..].iter_mut().zip(sums) {
                *sum = sum.saturating_add(part);
            }
        } else {
            add_means(&mut self.cpu, samples.cpu_sums(), time);
        }
        if let Some((mean, peak, own)) = totals.and_then(|t| t.rss) {
            let own = own.min(mean);
            let sums = [1, u128::from(mean), u128::from(own), u128::from(mean - own)];
            add_means(&mut self.rss, sums, time);
            self.add_peak(peak, peak.saturating_sub(own));
        } else {
            add_means(&mut self.rss, samples.rss_sums(), time);
            if let Some((peak, without)) = samples.rss_peak() {
                self.add_peak(peak, without);
            }
        }
    }

    /// Takes a run's peak into the highest.
    fn add_peak(&mut self, peak: u64, without: u64) {
        let (highest, highest_wo) = self.peak.unwrap_or((0, 0));
        self.peak = Some((highest.max(peak), highest_wo.max(without)));
    }

    /// Puts these figures in place of those `stats` took from the samples.
    pub fn apply(&self, stats: &mut Stats) {
        let [time, measured, own, without] = self.cpu;
        stats.cpu_mean = ratio(measured, time);
        stats.cpu_own = ratio(own, time);
        stats.cpu_mean_wo = ratio(without, time);
        let [time, measured, own, without] = self.rss;
        stats.rss_mean = ratio(measured, time);
        stats.rss_own = ratio(own, time);
        stats.rss_mean_wo = ratio(without, time);
        stats.rss_peak = self.peak.map(|(p, _)| p);
        stats.rss_peak_wo = self.peak.map(|(_, p)| p);
    }
}

/// Gives the drawn time the figures of all the time, for a report in which they are the same
/// time.
pub fn copy_means(from: &Stats, to: &mut Stats) {
    to.cpu_mean = from.cpu_mean;
    to.cpu_own = from.cpu_own;
    to.cpu_mean_wo = from.cpu_mean_wo;
    to.rss_mean = from.rss_mean;
    to.rss_own = from.rss_own;
    to.rss_mean_wo = from.rss_mean_wo;
    to.rss_peak = from.rss_peak;
    to.rss_peak_wo = from.rss_peak_wo;
}
