//! The `full` bench profile: a fleet with every ambient effect on at once.
//!
//! Must not know: how frames are timed or reported.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::model::types::{Activity, BlockReason, FleetView, PlanLimit, Session};

/// Ships in the fleet.
const SHIPS: usize = 12;
/// Index of the ship that sails from the fishing grounds to the pier when `arrived` turns true.
pub const VOYAGER: usize = 11;
/// Subagents of the four working ships, one per ship: the catch's dories scale with them.
const CREWS: [u32; 4] = [12, 8, 4, 2];
/// Tokens per minute of a working ship: from `CATCH_HEAVY`, so every catch is level 3.
const TOKENS_PER_MIN: u32 = 7_200;

/// The activity of ship `i`: 4 working, 2 burning, 3 frozen, 3 blocked at the pier. Until
/// `arrived`, the voyager is still working, so it sails to the pier when the flag turns true.
fn activity(i: usize, now_ms: u64, arrived: bool) -> Activity {
    match i {
        0..=3 => Activity::Working,
        4..=5 => Activity::Error {
            message: "request failed".to_string(),
            since_ms: now_ms - 90_000,
        },
        6..=8 => Activity::Limited {
            resets_at_s: now_ms / 1000 + 3_600,
            since_ms: now_ms - 120_000,
        },
        VOYAGER if !arrived => Activity::Working,
        _ => Activity::Blocked {
            reason: BlockReason::Permission {
                tool: "Bash".to_string(),
            },
            since_ms: now_ms - 30_000 - i as u64 * 1_000,
        },
    }
}

/// The `full` fleet of 12 under a plan limit: the alarm is on and the sea ice is full.
pub fn full_fleet(now_ms: u64, arrived: bool) -> FleetView {
    let ships = (0..SHIPS)
        .map(|i| {
            let n = u32::try_from(i).unwrap_or(0);
            let working = matches!(activity(i, now_ms, arrived), Activity::Working);
            Session {
                id: format!("bench-session-{i:02}"),
                pid: 1000 + n,
                cwd: PathBuf::from(format!("/work/project-{i}")),
                name: format!("project-{i}"),
                activity: activity(i, now_ms, arrived),
                model: Some("opus".to_string()),
                branch: Some("main".to_string()),
                context: None,
                tokens_per_min: if working { TOKENS_PER_MIN } else { 0 },
                subagents: CREWS.get(i).copied().unwrap_or(0),
                turn_started_ms: Some(now_ms - 20_000),
                doing: Some("editing a file".to_string()),
                usage_share_pct: Some(8),
                hooks_seen: true,
                compaction: None,
                cache: None,
                sign_ms: None,
            }
        })
        .collect();
    FleetView {
        ships,
        hidden: BTreeSet::new(),
        total: SHIPS,
        keeper: None,
        keeper_adopted: false,
        usage: None,
        plan_limit: Some(PlanLimit {
            window: "5-hour".to_string(),
            resets_at_s: now_ms / 1000 + 3_600,
            hit_ms: now_ms,
        }),
        hooks_installed: true,
        clashes: std::collections::BTreeMap::new(),
        turns: std::collections::BTreeMap::new(),
    }
}
