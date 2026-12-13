//! Every stated performance budget of the app, once. The numbers and words are those of
//! CONSTRAINTS.md ("Measured, not yet enforced"); a change there is a change here, and no
//! other source file writes a budget's number. The memory budgets of [`DECIDED`] are the one
//! exception: the owner's decision on issue 309, which CONSTRAINTS.md is to state once it is
//! met.
//!
//! Must not know: how a figure is measured or printed.

use super::figure::Unit;

/// One stated budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// The name a figure judged against it carries.
    pub key: &'static str,
    /// The stated number, in `unit`.
    pub limit: u64,
    /// What `limit` is counted in.
    pub unit: Unit,
    /// True for "at most", false for "under": whether a value equal to the limit passes.
    pub at_limit: bool,
    /// The words of CONSTRAINTS.md.
    pub words: &'static str,
}

impl Budget {
    /// True when `value`, in the budget's unit, is within it.
    pub fn holds(&self, value: u64) -> bool {
        value < self.limit || (self.at_limit && value == self.limit)
    }
}

/// A budget worded "under".
const fn under(key: &'static str, limit: u64, unit: Unit, words: &'static str) -> Budget {
    Budget {
        key,
        limit,
        unit,
        at_limit: false,
        words,
    }
}

/// A budget worded "at most".
const fn at_most(key: &'static str, limit: u64, unit: Unit, words: &'static str) -> Budget {
    Budget {
        at_limit: true,
        ..under(key, limit, unit, words)
    }
}

/// Mean compose + diff time of a frame.
pub const FRAME_MEAN: Budget = under("frame_mean", 3_000, Unit::Us, "mean under 3 ms");
/// 99th percentile of compose + diff time.
pub const FRAME_P99: Budget = at_most("frame_p99", 10_000, Unit::Us, "p99 at most 10 ms");
/// Mean share of the window's cells changed per frame, in hundredths of a percent.
pub const CHANGED_CELLS: Budget = at_most(
    "changed_cells",
    1_000,
    Unit::PctX100,
    "mean at most 10% at every window size",
);
/// [`CHANGED_CELLS`] with light or normal drifting snow (record 0112). The heavier two have no
/// budget of changed cells; every other budget binds them. The owner's decision of 2026-12-12:
/// the hard limit is 20%; 15% is the goal, which a `Budget` does not carry (a figure between
/// the two passes and is reported in the pull request, not by the bench).
pub const CHANGED_CELLS_SNOW: Budget = at_most(
    "changed_cells_snow",
    2_000,
    Unit::PctX100,
    "at most 20% with light or normal snow (goal 15%)",
);
/// Mean output bytes per frame.
pub const BYTES_PER_FRAME: Budget = under(
    "bytes_per_frame",
    100_000,
    Unit::Bytes,
    "mean under 100 KB = 100,000 B at every window size up to 4000 x 1000",
);
/// Process CPU of the live bench, in hundredths of a percent of one core.
pub const CPU_MEAN: Budget = under("cpu_mean", 200, Unit::PctX100, "under 2%");
/// Time to the first frame with 20 transcripts of 2 MiB.
pub const FIRST_FRAME: Budget = at_most("first_frame", 500, Unit::Ms, "at most 500 ms");
/// Time of `ccworld hook` with a 5 MB payload.
pub const HOOK: Budget = at_most("hook", 50, Unit::Ms, "at most 50 ms");
/// Time to parse one 4 MiB line of JSON.
pub const JSON_LINE: Budget = at_most("json_line", 40_000, Unit::Us, "at most 40 ms");
/// Time to parse 10,000 lines of 320 B of JSON.
pub const JSON_LINES: Budget = at_most("json_lines", 20_000, Unit::Us, "at most 20 ms");

/// Mean memory footprint of the live bench. 1 MB is 1,000,000 B, as for the bytes budget.
pub const FOOTPRINT_MEAN: Budget = under(
    "footprint_mean",
    15_000_000,
    Unit::Bytes,
    "footprint mean under 15 MB",
);
/// Median memory footprint.
pub const FOOTPRINT_MEDIAN: Budget = under(
    "footprint_median",
    15_000_000,
    Unit::Bytes,
    "footprint median under 15 MB",
);
/// 99th percentile of the memory footprint.
pub const FOOTPRINT_P99: Budget = under(
    "footprint_p99",
    20_000_000,
    Unit::Bytes,
    "footprint p99 under 20 MB",
);

/// The budgets the owner decided that CONSTRAINTS.md does not state yet.
pub const DECIDED: [Budget; 3] = [FOOTPRINT_MEAN, FOOTPRINT_MEDIAN, FOOTPRINT_P99];

/// Every budget, in the order CONSTRAINTS.md states them.
pub const ALL: [Budget; 10] = [
    FRAME_MEAN,
    FRAME_P99,
    CHANGED_CELLS,
    CHANGED_CELLS_SNOW,
    BYTES_PER_FRAME,
    CPU_MEAN,
    FIRST_FRAME,
    HOOK,
    JSON_LINE,
    JSON_LINES,
];

#[cfg(test)]
mod tests;
