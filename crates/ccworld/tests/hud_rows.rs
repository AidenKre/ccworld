//! Adversarial tests for the words on screen (spec R34 to R38): ship labels at the edges of
//! their figures, the top bar's usage and counts at their widest, the detail panel's lines with
//! hostile text, and the notices beside the bar. Everything goes through the public API with
//! hand-made sessions; every value is invented.

use std::path::PathBuf;

use ccworld::model::types::{
    Activity, BlockReason, FleetView, PlanLimit, Session, Usage, UsageWindow,
};
use ccworld::ui::hud::{Hud, draw_hud};
use ccworld::ui::labels::{COVERED, MIN_COLS, MIN_ROWS, TextGrid};
use ccworld::ui::text::LocalTime;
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

/// R36: the top bar's usage, resets and counts.
#[cfg(test)]
#[path = "hud_rows/top_bar.rs"]
mod top_bar;

/// R37: the detail panel's two lines.
#[cfg(test)]
#[path = "hud_rows/panel.rs"]
mod panel;

/// R38: the notices beside the top bar.
#[cfg(test)]
#[path = "hud_rows/notices.rs"]
mod notices;

/// 2023-11-15 00:00:00 UTC, a Wednesday.
const DAY0: u64 = 1_700_006_400;
const NOW_S: u64 = DAY0 + 10 * 3600;
const NOW_MS: u64 = NOW_S * 1000;
const AT_1305: u64 = DAY0 + 13 * 3600 + 300;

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
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: None,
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
    text(&ship_label(s, NOW_MS))
}

fn win(used_pct: u32, resets_at_s: u64) -> UsageWindow {
    UsageWindow {
        used_pct,
        resets_at_s,
    }
}

fn view_of(ships: Vec<Session>) -> FleetView {
    FleetView {
        total: ships.len(),
        ships,
        hooks_installed: true,
        clashes: std::collections::BTreeMap::new(),
        ..FleetView::default()
    }
}

fn draw(view: &FleetView, selected: Option<&Session>, notices: &[String]) -> TextGrid {
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    let hud = Hud {
        view,
        selected,
        rename: None,
        notices,
        now_ms: NOW_MS,
        local: LocalTime::utc(),
    };
    draw_hud(&mut grid, &hud);
    grid
}

/// The row as text, an empty cell as `.`, the cell under a wide char skipped.
fn row_text(grid: &TextGrid, row: u16) -> String {
    (0..grid.cols())
        .filter_map(|c| match grid.get(c, row) {
            Some((COVERED, _)) => None,
            Some((ch, _)) => Some(ch),
            None => Some('.'),
        })
        .collect()
}
