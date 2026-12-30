//! Adds samples up. Every sample counts for the time it stands for (`dt_ms`), so a run
//! thinned by the sampler, whose old samples are every second or fourth one, weighs the same
//! as one that was not. Per-frame figures count for the frames too, so a mean frame time is
//! the mean of frames and not of seconds.
//!
//! Must not know: files, or how figures are shown.

use super::super::counters::PHASES;
use super::super::summary::PCT_SCALE;
use super::read::Sample;

/// Everything a group of samples adds up to. Percent is of one core times 100; times are
/// microseconds; sizes are bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Time the samples stand for, in milliseconds.
    pub time_ms: u64,
    /// Milliseconds of it that CPU readings in the files cover.
    pub cpu_read_ms: u64,
    /// Milliseconds of it that footprint readings cover.
    pub footprint_read_ms: u64,
    /// CPU: mean as measured.
    pub cpu_mean: Option<u64>,
    /// CPU: mean without the profiler and the debug log.
    pub cpu_mean_wo: Option<u64>,
    /// CPU: what the profiler and the log took, on average.
    pub cpu_own: Option<u64>,
    /// CPU: 95th percentile of the windows, as measured.
    pub cpu_p95: Option<u64>,
    /// CPU: the same without the profiler and the log.
    pub cpu_p95_wo: Option<u64>,
    /// CPU: the busiest window, as measured.
    pub cpu_max: Option<u64>,
    /// CPU: the same without the profiler and the log.
    pub cpu_max_wo: Option<u64>,
    /// Memory: mean as measured.
    pub rss_mean: Option<u64>,
    /// Memory: mean less the profiler's estimate of its own buffers.
    pub rss_mean_wo: Option<u64>,
    /// Memory: the profiler's estimate of its own buffers, on average.
    pub rss_own: Option<u64>,
    /// Memory: the most seen, as measured.
    pub rss_peak: Option<u64>,
    /// Memory: the most seen less the estimate at that reading.
    pub rss_peak_wo: Option<u64>,
    /// Footprint: mean, as measured (the profiler's part not taken off).
    pub footprint_mean: Option<u64>,
    /// Footprint: median.
    pub footprint_median: Option<u64>,
    /// Footprint: 99th percentile.
    pub footprint_p99: Option<u64>,
    /// The share of the time the footprint calls took, percent of a core times 100.
    pub footprint_calls: Option<u64>,
    /// Mean frame time.
    pub frame_mean_us: Option<u64>,
    /// Bytes sent per frame, on average.
    pub bytes_per_frame: Option<u64>,
    /// Bytes sent per second, on average.
    pub bytes_per_s: Option<u64>,
    /// Each phase's share of frame time, percent times 100.
    pub phase_share: [Option<u64>; PHASES],
}

/// A group of samples being added up.
#[derive(Default)]
pub struct Acc {
    /// Time stood for.
    time: u128,
    /// Milliseconds covered by CPU readings, then by footprint readings.
    read_ms: [u128; 2],
    /// Windows with a CPU figure: (measured, without, weight).
    cpu: Vec<(u64, u64, u64)>,
    /// Weight of the CPU windows, and weighted sums of measured, own and without.
    cpu_sums: [u128; 4],
    /// Weight of the readings with memory, then weighted sums of rss, own and without.
    rss_sums: [u128; 4],
    /// Peak resident memory as measured, and without.
    rss_peak: Option<(u64, u64)>,
    /// Footprint readings: (bytes, time each stands for).
    footprint: Vec<(u64, u64)>,
    /// Microseconds of footprint calls.
    footprint_call_us: u128,
    /// Weighted frames, frame microseconds, bytes, bytes per second.
    frame_sums: [u128; 4],
    /// Weighted microseconds of each phase.
    phases: [u128; PHASES],
}

/// `a / b` rounded to nearest; `None` for no weight.
pub(super) fn ratio(a: u128, b: u128) -> Option<u64> {
    let q = a.saturating_add(b / 2).checked_div(b)?;
    Some(u64::try_from(q).unwrap_or(u64::MAX))
}

/// The middle value by weight: the mean of the two when the weight splits evenly between them.
fn median(points: &[(u64, u64)]) -> Option<u64> {
    let mut sorted: Vec<(u64, u64)> = points.iter().copied().filter(|(_, w)| *w > 0).collect();
    sorted.sort_unstable();
    let total: u128 = sorted.iter().map(|(_, w)| u128::from(*w)).sum();
    let mut seen = 0u128;
    let mut lower = None;
    sorted.iter().find_map(|(v, w)| {
        seen += u128::from(*w);
        if seen * 2 >= total {
            lower.get_or_insert(*v);
        }
        (seen * 2 > total).then(|| u64::midpoint(lower.unwrap_or(*v), *v))
    })
}

/// Adds `a * b` to `sum`, stopping at the largest number there is.
fn bump(sum: &mut u128, a: u128, b: u128) {
    *sum = sum.saturating_add(a.saturating_mul(b));
}

/// The value below which `p` percent of the weight lies (nearest rank); `None` for no weight.
fn percentile(points: &[(u64, u64)], p: u128) -> Option<u64> {
    let mut sorted: Vec<(u64, u64)> = points.iter().copied().filter(|(_, w)| *w > 0).collect();
    sorted.sort_unstable();
    let total: u128 = sorted.iter().map(|(_, w)| u128::from(*w)).sum();
    let mut seen = 0u128;
    sorted.iter().find_map(|(v, w)| {
        seen += u128::from(*w);
        (seen * 100 >= p * total).then_some(*v)
    })
}

impl Acc {
    /// Adds one sample.
    pub fn add(&mut self, s: &Sample) {
        let w = u128::from(s.dt_ms);
        if w == 0 {
            return;
        }
        self.time = self.time.saturating_add(w);
        self.read_ms[0] += u128::from(s.cpu_read_ms);
        self.read_ms[1] += u128::from(s.footprint_read_ms);
        self.add_cpu(s, w);
        self.add_rss(s, w);
        if let Some(bytes) = s.footprint {
            self.footprint.push((bytes, s.footprint_ms));
        }
        self.footprint_call_us = self
            .footprint_call_us
            .saturating_add(u128::from(s.footprint_call_us));
        // A run file is read from disk and may say anything, so every product of two of its
        // numbers saturates instead of wrapping or panicking.
        let frames = w.saturating_mul(u128::from(s.frames));
        bump(&mut self.frame_sums[0], frames, 1);
        bump(&mut self.frame_sums[1], frames, u128::from(s.frame_mean_us));
        bump(&mut self.frame_sums[2], w, u128::from(s.bytes));
        let per_s = u128::from(s.bytes) * 1000 / u128::from(s.interval_ms.max(1));
        bump(&mut self.frame_sums[3], w, per_s);
        for (sum, mean) in self.phases.iter_mut().zip(s.phase_mean_us) {
            bump(sum, frames, u128::from(mean));
        }
    }

    /// The CPU of one sample, if it carries any: what it cost to be sampled is taken out over
    /// the window the figure covers.
    fn add_cpu(&mut self, s: &Sample, w: u128) {
        let Some(pct) = s.cpu_pct_x100 else {
            return;
        };
        let window_us = s
            .cpu_window_s
            .filter(|n| *n > 0)
            .map_or(u128::from(s.interval_ms.max(1)) * 1000, |n| {
                u128::from(n) * 1_000_000
            });
        let sampler = u128::from(s.self_wall_us) * u128::from(PCT_SCALE) / window_us;
        let log = u128::from(s.log_busy_us) * u128::from(PCT_SCALE) / (w * 1000);
        let own = u64::try_from(sampler + log).unwrap_or(u64::MAX);
        let without = pct.saturating_sub(own);
        let weight = u64::try_from(w).unwrap_or(u64::MAX);
        self.cpu.push((pct, without, weight));
        let own = own.min(pct);
        bump(&mut self.cpu_sums[0], w, 1);
        bump(&mut self.cpu_sums[1], w, u128::from(pct));
        bump(&mut self.cpu_sums[2], w, u128::from(own));
        bump(&mut self.cpu_sums[3], w, u128::from(without));
    }

    /// The memory of one sample, if it carries any.
    fn add_rss(&mut self, s: &Sample, w: u128) {
        let Some(rss) = s.rss else {
            return;
        };
        let without = rss.saturating_sub(s.self_rss_est);
        bump(&mut self.rss_sums[0], w, 1);
        bump(&mut self.rss_sums[1], w, u128::from(rss));
        bump(
            &mut self.rss_sums[2],
            w,
            u128::from(s.self_rss_est.min(rss)),
        );
        bump(&mut self.rss_sums[3], w, u128::from(without));
        let (peak, peak_wo) = self.rss_peak.unwrap_or((0, 0));
        self.rss_peak = Some((peak.max(rss), peak_wo.max(without)));
    }

    /// Milliseconds the samples added stand for.
    pub(super) fn time_ms(&self) -> u128 {
        self.time
    }

    /// The weight of the CPU readings, then the weighted sums of measured, the profiler's and
    /// without.
    pub(super) fn cpu_sums(&self) -> [u128; 4] {
        self.cpu_sums
    }

    /// The same for resident memory.
    pub(super) fn rss_sums(&self) -> [u128; 4] {
        self.rss_sums
    }

    /// The most resident memory seen, and less the profiler's estimate.
    pub(super) fn rss_peak(&self) -> Option<(u64, u64)> {
        self.rss_peak
    }

    /// The figures of what was added.
    pub fn stats(&self) -> Stats {
        let [cw, measured, own, without] = self.cpu_sums;
        let measured_pts: Vec<(u64, u64)> = self.cpu.iter().map(|(m, _, w)| (*m, *w)).collect();
        let without_pts: Vec<(u64, u64)> = self.cpu.iter().map(|(_, o, w)| (*o, *w)).collect();
        let [rw, rss, rss_own, rss_wo] = self.rss_sums;
        let [frames, frame_us, bytes, per_s] = self.frame_sums;
        let phase_total = self.phases.iter().fold(0u128, |t, p| t.saturating_add(*p));
        let (held, held_ms) = self
            .footprint
            .iter()
            .fold((0u128, 0u128), |(sum, ms), (v, w)| {
                let weighted = u128::from(*v).saturating_mul(u128::from(*w));
                (sum.saturating_add(weighted), ms + u128::from(*w))
            });
        let calls = self.footprint_call_us.saturating_mul(u128::from(PCT_SCALE));
        let footprint_calls = ratio(calls, self.time.saturating_mul(1000));
        let [cpu_read_ms, footprint_read_ms] = self
            .read_ms
            .map(|ms| u64::try_from(ms.min(self.time)).unwrap_or(u64::MAX));
        Stats {
            cpu_read_ms,
            footprint_read_ms,
            footprint_mean: ratio(held, held_ms),
            footprint_median: median(&self.footprint),
            footprint_p99: percentile(&self.footprint, 99),
            footprint_calls: footprint_calls.filter(|_| !self.footprint.is_empty()),
            time_ms: u64::try_from(self.time).unwrap_or(u64::MAX),
            cpu_mean: ratio(measured, cw),
            cpu_mean_wo: ratio(without, cw),
            cpu_own: ratio(own, cw),
            cpu_p95: percentile(&measured_pts, 95),
            cpu_p95_wo: percentile(&without_pts, 95),
            cpu_max: measured_pts.iter().map(|(v, _)| *v).max(),
            cpu_max_wo: without_pts.iter().map(|(v, _)| *v).max(),
            rss_mean: ratio(rss, rw),
            rss_mean_wo: ratio(rss_wo, rw),
            rss_own: ratio(rss_own, rw),
            rss_peak: self.rss_peak.map(|(p, _)| p),
            rss_peak_wo: self.rss_peak.map(|(_, p)| p),
            frame_mean_us: ratio(frame_us, frames),
            bytes_per_frame: ratio(bytes, frames),
            bytes_per_s: ratio(per_s, self.time),
            phase_share: self
                .phases
                .map(|p| ratio(p.saturating_mul(u128::from(PCT_SCALE)), phase_total)),
        }
    }
}

#[cfg(test)]
mod tests;
