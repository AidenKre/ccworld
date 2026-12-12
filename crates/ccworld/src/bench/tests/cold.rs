//! Tests for the output budget of a fleet whose prompt caches are going cold: the crystal
//! while it grows must cost no more to write than the crystal once it has set.

use super::*;
use crate::model::types::CacheClock;

/// Cache age, in milliseconds, with the ships' crystal half grown: five minutes from cold.
const MID_FREEZE_MS: u64 = 3_300_000;
/// Cache age past the cache's life: the crystal has set.
const FROZEN_MS: u64 = 3_700_000;

/// Mean bytes a frame and mean changed share, in tenths of a percent, of the full fleet on
/// a `cols` x `rows` terminal when every cache was last sent `age_ms` ago, or has no clock.
fn fleet_cost(age_ms: Option<u64>, cols: u16, rows: u16, text_scale: bool) -> (u64, u64) {
    let mut view = full_fleet(NOW_MS, true);
    for s in &mut view.ships {
        s.cache = age_ms.map(|age| CacheClock {
            sent_ms: NOW_MS - age,
            lifetime_ms: 3_600_000,
            tokens: 158_000,
        });
    }
    let run = settled_view(&view, cols, rows, Caps { text_scale }, None);
    let mean = run.1.iter().sum::<u64>() / run.1.len() as u64;
    (mean, mean_share_permille(&run))
}

#[test]
fn twelve_ships_going_cold_hold_the_byte_and_cell_budgets_all_the_way_to_frozen() {
    for (cols, rows, text_scale) in [(272, 80, true), (136, 40, false)] {
        let bare = fleet_cost(None, cols, rows, text_scale);
        let mid = fleet_cost(Some(MID_FREEZE_MS), cols, rows, text_scale);
        let set = fleet_cost(Some(FROZEN_MS), cols, rows, text_scale);
        assert_ne!(mid.0, bare.0, "{cols}x{rows}: no crystal drawn mid-freeze");
        assert_ne!(set.0, bare.0, "{cols}x{rows}: no crystal drawn once frozen");
        assert_ne!(mid.0, set.0, "{cols}x{rows}: mid-freeze looks frozen");
        for (name, (bytes, share)) in [("mid-freeze", mid), ("frozen", set)] {
            assert!(
                bytes < 40_000,
                "{cols}x{rows} {name}: {bytes} bytes a frame"
            );
            assert!(
                CHANGED_CELLS_SNOW.holds(share * 10),
                "{cols}x{rows} {name}: {share} per mille change"
            );
        }
    }
}
