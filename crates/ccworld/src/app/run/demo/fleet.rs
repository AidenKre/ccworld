//! The made-up fleet of `ccworld demo`: who is in the harbour at each moment of a loop.
//!
//! Must not know: files, the terminal, or where a real fleet comes from.

use std::path::PathBuf;

use crate::model::types::{Activity, BlockReason, Context, FleetView, Session, Usage, UsageWindow};

/// Milliseconds after which the story starts again.
pub const LOOP_MS: u64 = 40_000;
/// When the ship with agents has them out.
const CREW_MS: (u64, u64) = (4_000, 31_000);
/// When one ship has finished its turn.
const DONE_MS: (u64, u64) = (8_000, 24_000);
/// When one ship waits at the pier for permission.
const ASKS_MS: (u64, u64) = (13_000, 29_000);
/// When one ship burns after a failed turn.
const FIRE_MS: (u64, u64) = (19_000, 34_000);

/// Made-up plan usage, the windows ending so long after the demo began.
fn usage(began_s: u64) -> Usage {
    let window = |used_pct, lasts_s| {
        Some(UsageWindow {
            used_pct,
            resets_at_s: began_s + lasts_s,
        })
    };
    Usage {
        five_hour: window(31, 3 * 3_600),
        seven_day: window(44, 3 * 86_400),
    }
}

/// The fleet `t_ms` after the demo began, at the wall clock `now_ms`. Every loop of
/// [`LOOP_MS`] is the same, and it ends as it began.
#[must_use]
pub fn fleet(t_ms: u64, now_ms: u64) -> FleetView {
    let at = t_ms % LOOP_MS;
    // How long ago the state that holds from `from` until `to` began, if it holds now.
    let within = |(from, to): (u64, u64)| (from..to).contains(&at).then(|| at - from);
    let since = |age: u64| now_ms.saturating_sub(age);
    let done = within(DONE_MS).map(|age| Activity::Done {
        since_ms: since(age),
    });
    let asks = within(ASKS_MS).map(|age| Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "Bash".to_string(),
        },
        since_ms: since(age),
    });
    let fire = within(FIRE_MS).map(|age| Activity::Error {
        message: "the API request failed".to_string(),
        since_ms: since(age),
    });
    let mut crew = ship("recipe-box", "adding a search box", None, now_ms);
    crew.subagents = if within(CREW_MS).is_some() { 3 } else { 0 };
    crew.tokens_per_min = 7_200;
    let idle = Activity::Anchored {
        since_ms: since(600_000),
    };
    let ships = vec![
        crew,
        ship("weather-bot", "writing the tests", done, now_ms),
        ship("star-atlas", "tidying the build", asks, now_ms),
        ship("tide-tables", "reading the docs", fire, now_ms),
        ship("pixel-garden", "resting", Some(idle), now_ms),
    ];
    FleetView {
        total: ships.len(),
        ships,
        hooks_installed: true,
        usage: Some(usage(since(t_ms) / 1000)),
        ..FleetView::default()
    }
}

/// The ship `name`, working on `doing` unless `rest` says what else it is at.
fn ship(name: &str, doing: &str, rest: Option<Activity>, now_ms: u64) -> Session {
    let activity = rest.unwrap_or(Activity::Working);
    let working = activity == Activity::Working;
    Session {
        id: format!("demo-{name}"),
        pid: 0,
        cwd: PathBuf::from(name),
        name: name.to_string(),
        activity,
        model: Some("opus".to_string()),
        branch: Some("main".to_string()),
        context: Some(Context {
            used_tokens: 64_000,
            point_tokens: Some(160_000),
        }),
        tokens_per_min: if working { 2_400 } else { 0 },
        subagents: 0,
        turn_started_ms: working.then(|| now_ms.saturating_sub(20_000)),
        doing: working.then(|| doing.to_string()),
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: Some(now_ms),
    }
}
