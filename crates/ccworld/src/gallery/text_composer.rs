//! The gallery entry for the text composer: a small fleet going through every state.
//!
//! Must not know: how the frames become a GIF, or where sessions come from.

use std::path::PathBuf;

use ccworld_term::{Caps, Frame};

use super::{Entry, RgbFrame, raster};
use crate::model::types::{Activity, BlockReason, FleetView, Session, Usage, UsageWindow};
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::rename::RenameState;

/// Window size of every frame, in cells.
const COLS: u16 = 84;
/// Window height in cells.
const ROWS: u16 = 9;
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 9);
/// The clock all frames share, in milliseconds.
const NOW_MS: u64 = 1_700_006_400_000;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "text-composer-states",
        title: "Text composer states",
        what_it_shows: "The text screen while three sessions go Working, Blocked, Done, \
            Anchored and Error, a notice arrives, the selection moves and a rename is typed.",
        check: &[
            "the top bar counts the sessions and the number that need you as they change",
            "each session line shows its name, then its figure in the state's colour: a speed when working, a wait when blocked, done and its age, or error",
            "the selection mark moves from the first line to the second and the panel follows",
            "the notice appears at the right of the top row, and goes when the next frame starts",
            "while renaming, the last row reads rename, the name, a colon and what is typed",
        ],
        fps: 2,
        scale: 2,
        frames: states,
    }]
}

/// One moment of the story: the three activities, the selected line, a notice, a rename buffer.
struct Scene {
    /// Activities of the three sessions, top to bottom.
    acts: [Activity; 3],
    /// Index of the selected session.
    selected: usize,
    /// A notice shown on the top row.
    notice: Option<&'static str>,
    /// Text typed into the rename editor, when it is open.
    rename: Option<&'static str>,
}

/// A session waiting on a question since `since_ms`.
fn blocked(since_ms: u64) -> Activity {
    Activity::Blocked {
        reason: BlockReason::Question,
        since_ms,
    }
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
        tokens_per_sec: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: Some("the tests".to_string()),
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
    }
}

/// The story, one scene per frame.
fn scenes() -> Vec<Scene> {
    let w = || Activity::Working;
    let done = || Activity::Done {
        since_ms: 1_700_006_395_000,
    };
    let anchored = || Activity::Anchored {
        since_ms: 1_700_005_800_000,
    };
    let error = || Activity::Error {
        message: "overloaded".to_string(),
        since_ms: 1_700_006_397_000,
    };
    let scene = |acts, selected, notice, rename| Scene {
        acts,
        selected,
        notice,
        rename,
    };
    let note = Some("api needs you");
    vec![
        scene([w(), w(), w()], 0, None, None),
        scene([blocked(1_700_006_398_000), w(), w()], 0, None, None),
        scene([blocked(1_700_006_380_000), w(), w()], 0, note, None),
        scene([blocked(1_700_006_375_000), w(), w()], 1, None, None),
        scene([blocked(1_700_006_370_000), done(), w()], 1, None, None),
        scene([blocked(1_700_006_365_000), anchored(), w()], 1, None, None),
        scene(
            [blocked(1_700_006_360_000), anchored(), error()],
            2,
            None,
            None,
        ),
        scene(
            [blocked(1_700_006_355_000), anchored(), error()],
            2,
            None,
            Some(""),
        ),
        scene(
            [blocked(1_700_006_350_000), anchored(), error()],
            2,
            None,
            Some("de"),
        ),
        scene(
            [blocked(1_700_006_345_000), anchored(), error()],
            2,
            None,
            Some("deploy"),
        ),
    ]
}

/// The frame for one scene.
fn compose(scene: &Scene) -> Frame {
    let names = [("api", 52), ("web", 41), ("deploy-bot", 33)];
    let ships: Vec<Session> = scene
        .acts
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let (name, tps) = names[i];
            let mut s = session(i, name, a.clone());
            if matches!(a, Activity::Working) {
                s.tokens_per_sec = tps;
            }
            s
        })
        .collect();
    let window = UsageWindow {
        used_pct: 61,
        resets_at_s: 1_700_013_600,
    };
    let view = FleetView {
        total: ships.len(),
        ships,
        usage: Some(Usage {
            five_hour: Some(window),
            seven_day: None,
        }),
        ..FleetView::default()
    };
    let id = format!("s{}", scene.selected);
    let rename = scene.rename.map(|b| {
        let mut r = RenameState::new(&id, "");
        r.buffer = b.to_string();
        r
    });
    let notices: Vec<String> = scene.notice.iter().map(ToString::to_string).collect();
    let input = ComposeInput {
        view: &view,
        selected: Some(&id),
        rename: rename.as_ref(),
        notices: &notices,
        now_ms: NOW_MS,
        offset_at: &|_| 0,
        t_ms: 0,
    };
    Composer::new().compose(&input, COLS, ROWS, Caps::default())
}

/// Every frame of the story.
pub(super) fn states() -> Vec<RgbFrame> {
    scenes()
        .iter()
        .map(|s| raster(&compose(s), CELL.0, CELL.1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{CELL, COLS, ROWS, compose, entries, scenes, states};

    #[test]
    fn the_story_has_one_distinct_frame_per_scene() {
        let frames = states();
        assert_eq!(frames.len(), scenes().len());
        for f in &frames {
            assert_eq!((f.width, f.height), (COLS * CELL.0, ROWS * CELL.1));
        }
        for pair in frames.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }

    #[test]
    fn the_notice_and_the_rename_reach_the_frame() {
        use ccworld_term::Cell;
        let scenes = scenes();
        let row = |i: usize, r: u16| -> String {
            let f = compose(&scenes[i]);
            (0..COLS)
                .filter_map(|c| match f.get(c, r) {
                    Some(Cell::Glyph { ch, .. }) => Some(ch),
                    _ => None,
                })
                .collect()
        };
        assert!(row(0, 0).contains("5h 61% · resets 02:00 · 3 sessions · 126 t/s"));
        assert!(row(2, 0).trim_end().ends_with("api needs you"));
        assert!(!row(3, 0).contains("needs you"));
        assert!(
            row(9, ROWS - 1)
                .trim_end()
                .ends_with("rename deploy-bot: deploy\u{258F}")
        );
        assert!(row(0, 3).starts_with("  web"));
        assert!(row(3, 3).starts_with("> web"));
    }

    #[test]
    fn the_entry_is_registered() {
        let e = entries();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].name, "text-composer-states");
        let all = crate::gallery::registry();
        assert!(all.iter().any(|x| x.name == "text-composer-states"));
    }
}
