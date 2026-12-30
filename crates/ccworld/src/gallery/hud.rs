//! Gallery entries for the heads-up display: the top bar as the fleet changes, and the detail
//! panel while a name is typed.
//!
//! Must not know: the real picture behind the text, where sessions come from.

use crate::ui::text::LocalTime;
use std::path::PathBuf;

use ccworld_term::{Cell, Frame, Style};

use super::{Entry, Rgb, RgbFrame, raster};
use crate::model::types::UsageWindow;
use crate::model::types::{Activity, BlockReason, FleetView, PlanLimit, Session, Usage};
use crate::ui::compose::tone_rgb;
use crate::ui::hud::{Hud, draw_hud};
use crate::ui::labels::{COVERED, MIN_COLS, MIN_ROWS, TextGrid};
use crate::ui::rename::RenameState;

/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 9);
/// The dark sea standing in for the picture.
const SEA: Rgb = Rgb::new(10, 24, 44);
/// The clock all frames share, in milliseconds.
const NOW_MS: u64 = 1_700_006_400_000;
/// The no-hooks notice as the terminal adapter and setup would word it.
const NOTICE: &str = "no hooks: run ccworld setup";

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "hud-events",
            title: "Top bar events",
            what_it_shows: "The top bar while sessions become blocked and are answered, a \
                notice appears and goes, and the plan limit is hit.",
            check: &[
                "the need you count rises with each blocked session and falls as they clear",
                "need you is in the alert colour when it is above zero and plain at zero",
                "the notice sits at the right end of the top row, in the alert colour",
                "the notice is gone in the next frame and leaves nothing behind",
                "the plan limit shows in red with its reset time",
                "the panel below stays whole, with s settings among the keys on its bottom border",
            ],
            fps: 2,
            scale: 1,
            frames: event_frames,
        },
        Entry {
            name: "panel-rename",
            title: "Panel and rename",
            what_it_shows: "The detail panel for a blocked session, then for a working one, \
                then the rename prompt as a new name is typed and saved, then that session \
                producing nothing.",
            check: &[
                "line one of the box says what the session is doing or asking",
                "line two shows the known facts; in the last frame the speed reads 0/min",
                "the box keeps its corners and borders in every frame",
                "while renaming, the second row reads rename, the name, a colon and the typed text",
                "the prompt hint reads Enter save, Esc cancel",
                "after saving, the new name shows in the box title",
            ],
            fps: 2,
            scale: 1,
            frames: rename_frames,
        },
    ]
}

fn session(i: usize, name: &str, activity: Activity) -> Session {
    Session {
        id: format!("s{i}"),
        pid: 1,
        cwd: PathBuf::from("work"),
        name: name.to_string(),
        activity,
        model: Some("opus".to_string()),
        branch: Some("main".to_string()),
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: Some(NOW_MS - 190_000),
        doing: None,
        usage_share_pct: Some(34),
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

/// A session waiting on permission to run `command` since five seconds ago.
fn blocked(i: usize, name: &str, command: &str) -> Session {
    let mut s = session(
        i,
        name,
        Activity::Blocked {
            reason: BlockReason::Permission {
                tool: "Bash".to_string(),
            },
            since_ms: NOW_MS - 5000,
        },
    );
    s.doing = Some(command.to_string());
    s
}

/// A session that is working at `rate` tokens a minute.
pub(super) fn working(i: usize, name: &str, rate: u32) -> Session {
    let mut s = session(i, name, Activity::Working);
    s.tokens_per_min = rate;
    s.doing = Some("editing src/main.rs".to_string());
    s
}

pub(super) fn view_of(ships: Vec<Session>, limit: bool) -> FleetView {
    FleetView {
        total: ships.len(),
        ships,
        usage: Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct: 61,
                resets_at_s: 1_700_013_600,
            }),
            seven_day: None,
        }),
        plan_limit: limit.then(|| PlanLimit {
            window: "5h".to_string(),
            resets_at_s: 1_700_013_600,
            hit_ms: NOW_MS,
        }),
        ..FleetView::default()
    }
}

/// The text grid as a frame over the sea. The cell a wide char covers stays `Covered`, so a
/// NUL never becomes a glyph.
fn to_frame(grid: &TextGrid) -> Frame {
    let style = |fg: Rgb, bold: bool| Style { fg, bg: SEA, bold };
    let mut frame = Frame::new(
        grid.cols(),
        grid.rows(),
        Cell::Glyph {
            ch: ' ',
            style: style(SEA, false),
        },
    );
    for (col, row, ch, tone) in grid.cells() {
        let cell = if ch == COVERED {
            Cell::Covered
        } else {
            Cell::Glyph {
                ch,
                style: style(tone_rgb(tone), tone.is_bold()),
            }
        };
        frame.set(col, row, cell);
    }
    frame
}

/// One frame of the display for a fleet, a selection, a rename buffer and notices.
fn picture(
    view: &FleetView,
    selected: usize,
    rename: Option<&str>,
    notices: &[String],
) -> RgbFrame {
    picture_at(view, selected, rename, notices, LocalTime::utc())
}

/// [`picture`] with the times written as `local` says.
pub(super) fn picture_at(
    view: &FleetView,
    selected: usize,
    rename: Option<&str>,
    notices: &[String],
    local: LocalTime<'_>,
) -> RgbFrame {
    picture_when(view, selected, rename, notices, (local, NOW_MS))
}

/// [`picture_at`] with the clock at `at.1` milliseconds, for the time left to a reset.
pub(super) fn picture_when(
    view: &FleetView,
    selected: usize,
    rename: Option<&str>,
    notices: &[String],
    at: (LocalTime<'_>, u64),
) -> RgbFrame {
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    let editor = rename.map(|b| {
        let id = view.ships.get(selected).map_or("", |s| s.id.as_str());
        let mut r = RenameState::new(id, "");
        r.buffer = b.to_string();
        r
    });
    let hud = Hud {
        view,
        selected: view.ships.get(selected),
        rename: editor.as_ref(),
        notices,
        now_ms: at.1,
        local: at.0,
    };
    draw_hud(&mut grid, &hud);
    raster(&to_frame(&grid), CELL.0, CELL.1)
}

/// The top bar through blocked sessions, a notice and the plan limit.
fn event_frames() -> Vec<RgbFrame> {
    let calm = || {
        vec![
            working(0, "api", 3_120),
            working(1, "web", 2_460),
            working(2, "docs", 1_800),
        ]
    };
    let with = |blocked_ids: &[usize]| {
        let mut ships = calm();
        for &i in blocked_ids {
            let names = ["api", "web", "docs"];
            ships[i] = blocked(i, names[i], "npm test");
        }
        ships
    };
    let notice = [NOTICE.to_string()];
    let scenes: [(FleetView, &[String]); 8] = [
        (view_of(calm(), false), &[]),
        (view_of(with(&[0]), false), &[]),
        (view_of(with(&[0, 1]), false), &[]),
        (view_of(with(&[0, 1, 2]), false), &[]),
        (view_of(with(&[2]), false), &[]),
        (view_of(calm(), false), &notice),
        (view_of(calm(), false), &[]),
        (view_of(calm(), true), &[]),
    ];
    scenes
        .iter()
        .map(|(view, notices)| picture(view, 0, None, notices))
        .collect()
}

/// The panel for a blocked session, a working one, the rename prompt, the saved name and the
/// same session at 0/min.
fn rename_frames() -> Vec<RgbFrame> {
    let ships = || {
        vec![
            blocked(0, "api-server", "npm test"),
            working(1, "web", 2_460),
        ]
    };
    let before = view_of(ships(), false);
    let mut after = view_of(ships(), false);
    after.ships[1].name = "web-shop".to_string();
    let mut frames = vec![
        picture(&before, 0, None, &[]),
        picture(&before, 1, None, &[]),
    ];
    for typed in ["", "w", "web-s", "web-shop"] {
        frames.push(picture(&before, 1, Some(typed), &[]));
    }
    frames.push(picture(&after, 1, None, &[]));
    after.ships[1].tokens_per_min = 0;
    frames.push(picture(&after, 1, None, &[]));
    frames
}

#[cfg(test)]
mod tests;
