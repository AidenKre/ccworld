//! A histogram with bounded memory, for the percentiles of a run that may last weeks.
//!
//! Values land in buckets that are exact up to 7 and then eight to an octave, so a percentile
//! is the top of its bucket: never below the true value and at most an eighth above it, and
//! never above the largest value seen.
//!
//! Must not know: what is being counted.

/// Values below this are their own bucket.
const EXACT: u64 = 8;
/// Buckets in one octave.
const PER_OCTAVE: u64 = 8;
/// Every bucket there can be: the 8 exact ones, then 8 for each octave from 2^3 to 2^63.
pub const BUCKETS: usize = 496;

/// The bucket `value` is counted in.
pub fn bucket(value: u64) -> usize {
    let index = if value < EXACT {
        value
    } else {
        let octave = u64::from(value.ilog2());
        let sub = (value >> (octave - 3)) & (PER_OCTAVE - 1);
        EXACT + (octave - 3) * PER_OCTAVE + sub
    };
    usize::try_from(index).map_or(BUCKETS - 1, |i| i.min(BUCKETS - 1))
}

/// The largest value counted in bucket `index`.
pub fn upper(index: usize) -> u64 {
    let index = index as u64;
    if index < EXACT {
        return index;
    }
    let octave = (index - EXACT) / PER_OCTAVE + 3;
    let sub = (index - EXACT) % PER_OCTAVE;
    let width = 1u64 << (octave - 3);
    // The top bucket reaches u64::MAX; computing it as a sum would overflow.
    ((PER_OCTAVE + sub) << (octave - 3)).saturating_add(width - 1)
}

/// How many values fell in each bucket, with the largest value seen.
#[derive(Clone, Debug)]
pub struct Hist {
    /// Counts by bucket.
    counts: Vec<u64>,
    /// Values counted.
    total: u64,
    /// The largest value counted; 0 while none is.
    max: u64,
}

impl Default for Hist {
    fn default() -> Hist {
        Hist::new()
    }
}

impl Hist {
    /// An empty histogram.
    pub fn new() -> Hist {
        Hist {
            counts: vec![0; BUCKETS],
            total: 0,
            max: 0,
        }
    }

    /// Counts one value.
    pub fn add(&mut self, value: u64) {
        self.add_many(bucket(value), 1, value);
    }

    /// Counts `n` values that all fell in `bucket`, the largest being `max`.
    pub fn add_many(&mut self, bucket: usize, n: u64, max: u64) {
        if n == 0 {
            return;
        }
        if let Some(slot) = self.counts.get_mut(bucket) {
            *slot = slot.saturating_add(n);
            self.total = self.total.saturating_add(n);
            self.max = self.max.max(max);
        }
    }

    /// Values counted.
    #[cfg(test)]
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The largest value counted; 0 while none is.
    pub fn max(&self) -> u64 {
        self.max
    }

    /// The value `percent` per cent of what was counted is at or under, rounded up to the top
    /// of its bucket and never above the largest value; 0 while nothing is counted.
    pub fn percentile(&self, percent: u64) -> u64 {
        if self.total == 0 {
            return 0;
        }
        let want = (u128::from(self.total) * u128::from(percent.min(100))).div_ceil(100);
        let want = u64::try_from(want).unwrap_or(u64::MAX).max(1);
        let mut seen = 0u64;
        for (index, n) in self.counts.iter().enumerate() {
            seen = seen.saturating_add(*n);
            if seen >= want {
                return upper(index).min(self.max);
            }
        }
        self.max
    }

    /// Bytes the histogram holds.
    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Hist>() + self.counts.len() * std::mem::size_of::<u64>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_values_are_exact_and_larger_ones_share_eighths_of_an_octave() {
        for v in 0..8 {
            let index = usize::try_from(v).unwrap();
            assert_eq!(bucket(v), index);
            assert_eq!(upper(index), v);
        }
        assert_eq!(bucket(8), 8);
        assert_eq!(upper(8), 8);
        assert_eq!(bucket(15), 15);
        assert_eq!(bucket(16), 16);
        assert_eq!(upper(16), 17);
        assert_eq!(bucket(18), 17);
        assert_eq!(bucket(95), bucket(88));
        assert_eq!(upper(bucket(95)), 95);
        assert_eq!(bucket(u64::MAX), BUCKETS - 1);
        assert_eq!(upper(BUCKETS - 1), u64::MAX);
    }

    #[test]
    fn every_value_is_under_its_bucket_top_and_within_an_eighth_of_it() {
        for v in (0..5_000u64).chain([1 << 20, (1 << 40) + 12_345, u64::MAX - 1, u64::MAX]) {
            let top = upper(bucket(v));
            assert!(top >= v, "{v} above its bucket top {top}");
            assert!(top - v <= v / 8, "{v} too far under {top}");
        }
        assert_eq!(upper(bucket(1) + 1), 2);
    }

    #[test]
    fn buckets_rise_with_the_value_and_tops_do_not_overlap() {
        let mut last = 0;
        for index in 1..BUCKETS {
            assert!(upper(index) > upper(index - 1), "bucket {index}");
            assert_eq!(bucket(upper(index)), index);
            last = upper(index);
        }
        assert_eq!(last, u64::MAX);
    }

    #[test]
    fn percentiles_of_a_small_series() {
        let mut h = Hist::new();
        assert_eq!(h.percentile(99), 0);
        for v in 1..=100u64 {
            h.add(v);
        }
        assert_eq!((h.total(), h.max()), (100, 100));
        assert_eq!(h.percentile(50), 51);
        assert_eq!(h.percentile(95), 95);
        assert_eq!(h.percentile(99), 100);
        assert_eq!(h.percentile(100), 100);
        assert_eq!(h.percentile(0), 1);
    }

    #[test]
    fn a_percentile_is_never_above_the_largest_value() {
        let mut h = Hist::new();
        h.add(100);
        assert_eq!(upper(bucket(100)), 103);
        assert_eq!(h.percentile(99), 100);
        h.add_many(bucket(9), 0, 9_999);
        assert_eq!(h.max(), 100);
        h.add_many(BUCKETS + 3, 5, 9_999);
        assert_eq!(h.total(), 1);
    }

    #[test]
    fn the_histogram_reports_its_size() {
        assert!(Hist::new().bytes() >= BUCKETS * 8);
    }
}
