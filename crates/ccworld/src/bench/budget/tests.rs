//! Tests for the budget table: its rows, their words and the verdict at each edge.

use super::*;

const CONSTRAINTS: &str = include_str!("../../../../../CONSTRAINTS.md");

#[test]
fn the_table_holds_each_stated_budget() {
    let got = ALL.map(|b| (b.key, b.limit, b.unit, b.at_limit));
    assert_eq!(
        got,
        [
            ("frame_mean", 3_000, Unit::Us, false),
            ("frame_p99", 15_000, Unit::Us, true),
            ("changed_cells", 1_000, Unit::PctX100, true),
            ("changed_cells_snow", 2_000, Unit::PctX100, true),
            ("bytes_per_frame", 100_000, Unit::Bytes, false),
            ("cpu_mean", 200, Unit::PctX100, false),
            ("first_frame", 500, Unit::Ms, true),
            ("hook", 50, Unit::Ms, true),
            ("json_line", 40_000, Unit::Us, true),
            ("json_lines", 20_000, Unit::Us, true),
            ("footprint_mean", 15_000_000, Unit::Bytes, false),
            ("footprint_median", 15_000_000, Unit::Bytes, false),
            ("footprint_p99", 20_000_000, Unit::Bytes, false),
        ]
    );
}

#[test]
fn every_budgets_words_are_those_of_constraints_md() {
    for budget in ALL {
        assert!(CONSTRAINTS.contains(budget.words), "{}", budget.words);
    }
}

#[test]
fn an_under_budget_passes_only_below_its_limit() {
    let limit = FRAME_MEAN.limit;
    assert!(FRAME_MEAN.holds(limit - 1));
    assert!(!FRAME_MEAN.holds(limit));
    assert!(!FRAME_MEAN.holds(limit + 1));
}

#[test]
fn an_at_most_budget_also_passes_at_its_limit() {
    let limit = FRAME_P99.limit;
    assert!(FRAME_P99.holds(limit - 1));
    assert!(FRAME_P99.holds(limit));
    assert!(!FRAME_P99.holds(limit + 1));
}
