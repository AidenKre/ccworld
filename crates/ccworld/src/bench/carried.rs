//! What a live run at another window size hands back: its memory and tick figures, read out of
//! the JSON its own process printed.
//!
//! Must not know: how that process is started.

use super::budget::{self, Budget};
use super::figure::Figure;
use super::live::{LiveSpec, scenario_of};

/// The figures taken from the run at another size: its memory, then its ticks.
pub const CARRIED: [(&str, Budget); 5] = [
    ("footprint_mean", budget::FOOTPRINT_MEAN),
    ("footprint_median", budget::FOOTPRINT_MEDIAN),
    ("footprint_p99", budget::FOOTPRINT_P99),
    ("tick_mean", budget::FRAME_MEAN),
    ("tick_p99", budget::FRAME_P99),
];
/// The carried figures of the JSON a run of `spec` printed; `None` when it is not that JSON.
pub fn figures_of(text: &str, spec: LiveSpec) -> Option<Vec<Figure>> {
    let json = ccworld_json::parse(text).ok()?;
    let all = json.get("figures")?.as_array()?;
    let scenario = scenario_of(&spec);
    let carried = CARRIED.iter().filter_map(|(key, budget)| {
        let found = all.iter().find(|f| {
            f.get("key").and_then(|k| k.as_str()) == Some(key)
                && f.get("scenario").and_then(|s| s.as_str()) == Some(&scenario)
        })?;
        let value = found.get("value")?.as_u64()?;
        Some(Figure {
            key,
            ..Figure::judged(budget, &scenario, value)
        })
    });
    Some(carried.collect())
}
