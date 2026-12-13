//! The window sizes a report's samples were taken at, and how often the size changed. A
//! sample counts for the time it stands for, as in every other figure (decision 0093), and
//! a change is counted between samples of one run only.
//!
//! Must not know: files, or how the figures are shown.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::super::summary::PCT_SCALE;
use super::figures::ratio;
use super::read::Sample;

/// How many of the sizes held longest are named.
const NAMED: usize = 4;

/// One window size and its share of the time that has a size, percent times 100.
#[derive(Debug, PartialEq, Eq)]
pub struct Size {
    /// Width in columns.
    pub cols: u64,
    /// Height in rows.
    pub rows: u64,
    /// Its share.
    pub share_pct_x100: u64,
}

/// The sizes of the runs of a report. Empty when no sample says its size.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sizes {
    /// The sizes held longest, longest first; equal ones by columns, then rows.
    pub named: Vec<Size>,
    /// How many further sizes were seen.
    pub others: u64,
    /// The share of those together, percent times 100.
    pub others_pct_x100: u64,
    /// Times a sample's size differed from the one before it in the same run.
    pub changes: u64,
}

/// Sizes being added up.
#[derive(Default)]
pub struct Tally {
    /// Milliseconds each `(cols, rows)` was held.
    held: BTreeMap<(u64, u64), u128>,
    /// Changes so far.
    changes: u64,
}

impl Tally {
    /// Adds the samples of one run, in time order.
    pub fn add_run(&mut self, samples: &[Sample]) {
        let mut before = None;
        for sample in samples.iter().filter(|s| s.dt_ms > 0) {
            let Some(size) = sample.size else {
                continue;
            };
            *self.held.entry(size).or_default() += u128::from(sample.dt_ms);
            if before.replace(size).is_some_and(|b| b != size) {
                self.changes += 1;
            }
        }
    }

    /// What was added.
    pub fn sizes(&self) -> Sizes {
        let total: u128 = self.held.values().sum();
        let share = |ms: u128| {
            let scaled = ms.saturating_mul(u128::from(PCT_SCALE));
            ratio(scaled, total).unwrap_or(0)
        };
        let mut longest: Vec<_> = self.held.iter().collect();
        // Stable, so equal times keep the map's order of columns, then rows.
        longest.sort_by_key(|(_, ms)| Reverse(**ms));
        let rest = longest.split_off(longest.len().min(NAMED));
        Sizes {
            named: longest
                .into_iter()
                .map(|(&(cols, rows), &ms)| Size {
                    cols,
                    rows,
                    share_pct_x100: share(ms),
                })
                .collect(),
            others: rest.len() as u64,
            others_pct_x100: share(rest.iter().map(|(_, ms)| **ms).sum()),
            changes: self.changes,
        }
    }
}
