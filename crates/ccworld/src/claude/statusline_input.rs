//! Reads the JSON Claude Code passes to the status line command.
//!
//! Must not know: state rules, pixels.

use crate::clock::plausible_epoch_s;
use crate::events::valid_session_id;
use ccworld_json::{Value, parse};

/// One usage window of the plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageWindow {
    /// Percent of the window used.
    pub used_pct: u32,
    /// When the window resets, in seconds since the epoch.
    pub resets_at_s: u64,
}

/// Plan usage as last reported.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Usage {
    /// The five-hour window.
    pub five_hour: Option<UsageWindow>,
    /// The seven-day window.
    pub seven_day: Option<UsageWindow>,
}

/// What one status line call tells ccworld: which session, when, and the plan usage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatuslineSnapshot {
    /// The session the call belongs to; passes [`valid_session_id`].
    pub session_id: String,
    /// When the call was seen, in milliseconds since the epoch.
    pub ts_ms: u64,
    /// The plan usage windows that were present.
    pub usage: Usage,
}

/// Reads the status line input `text`, stamping it `now_ms`.
///
/// `None` if the text is not JSON or has no usable `session_id`. A missing or damaged
/// window is `None` inside the usage; nothing else in the input is kept.
pub fn snapshot_from_json(text: &str, now_ms: u64) -> Option<StatuslineSnapshot> {
    let root = parse(text).ok()?;
    let session_id = root.get("session_id")?.as_str()?;
    if !valid_session_id(session_id) {
        return None;
    }
    let limits = root.get("rate_limits");
    let window = |key: &str| limits.and_then(|l| l.get(key)).and_then(read_window);
    Some(StatuslineSnapshot {
        session_id: session_id.to_string(),
        ts_ms: now_ms,
        usage: Usage {
            five_hour: window("five_hour"),
            seven_day: window("seven_day"),
        },
    })
}

fn read_window(v: &Value) -> Option<UsageWindow> {
    let pct = v.get("used_percentage")?.as_u64_rounded()?;
    Some(UsageWindow {
        used_pct: u32::try_from(pct).ok()?,
        resets_at_s: v.get("resets_at")?.as_u64().and_then(plausible_epoch_s)?,
    })
}
