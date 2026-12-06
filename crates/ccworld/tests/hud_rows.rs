//! Adversarial tests for the words on screen (spec R34 to R38): ship labels at the edges of
//! their figures, the top bar's usage and counts at their widest, the detail panel's lines with
//! hostile text, and the notices beside the bar. Everything goes through the public API with
//! hand-made sessions; every value is invented.

use std::path::PathBuf;

use ccworld::model::types::{Activity, BlockReason, Session};
use ccworld::ui::text::{Seg, Tone, ship_label, top_bar};

/// R34: the label under each ship.
#[cfg(test)]
#[path = "hud_rows/labels.rs"]
mod labels;

/// A real fleet fed by hand-made session files and events, for the stories below.
#[cfg(test)]
#[path = "hud_rows/fleet.rs"]
mod fleet;

/// R35: the ship cap and its count.
#[cfg(test)]
#[path = "hud_rows/cap.rs"]
mod cap;

/// 2023-11-15 00:00:00 UTC, a Wednesday.
const DAY0: u64 = 1_700_006_400;
const NOW_S: u64 = DAY0 + 10 * 3600;
const NOW_MS: u64 = NOW_S * 1000;
const AT_1305: u64 = DAY0 + 13 * 3600 + 300;

fn utc(_: u64) -> i32 {
    0
}

fn session(name: &str, activity: Activity) -> Session {
    Session {
        id: format!("id-{name}"),
        pid: 7,
        cwd: PathBuf::from("/srv/x"),
        name: name.into(),
        activity,
        model: None,
        branch: None,
        context: None,
        tokens_per_sec: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
    }
}

fn blocked(reason: BlockReason, ago_ms: u64) -> Activity {
    Activity::Blocked {
        reason,
        since_ms: NOW_MS - ago_ms,
    }
}

fn text(segs: &[Seg]) -> String {
    segs.iter().map(|(t, _)| t.as_str()).collect()
}

fn label(s: &Session) -> String {
    text(&ship_label(s, NOW_MS, &utc))
}
