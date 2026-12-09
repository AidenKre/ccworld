//! The walk keys pressed one after another over a full harbour, with the key named on screen.
//!
//! Must not know: files, terminals.

use ccworld_term::Caps;

use super::compose::session;
use super::voyage::{CELL, COLS, NOW_MS, ROWS, WARM_MS, fleet_view, warmed};
use super::{Entry, RgbFrame, raster};
use crate::model::types::{Activity, BlockReason, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::select::{Dir, Selection};

/// The keys pressed, in order.
const KEYS: [(char, Dir); 16] = [
    ('k', Dir::Up),
    ('j', Dir::Down),
    ('j', Dir::Down),
    ('k', Dir::Up),
    ('l', Dir::Right),
    ('k', Dir::Up),
    ('j', Dir::Down),
    ('h', Dir::Left),
    ('j', Dir::Down),
    ('j', Dir::Down),
    ('k', Dir::Up),
    ('k', Dir::Up),
    ('k', Dir::Up),
    ('j', Dir::Down),
    ('j', Dir::Down),
    ('j', Dir::Down),
];

/// A full harbour: eight blocked ships fill the pier, `p2` waiting longest so that the walk starts
/// on it, and four working ones are out fishing.
fn harbour() -> Vec<Session> {
    let mut out: Vec<Session> = (0..8_u64)
        .map(|i| {
            let wait = if i == 2 { 9 } else { i + 1 };
            let activity = Activity::Blocked {
                reason: BlockReason::Question,
                since_ms: NOW_MS - 60_000 * wait,
            };
            session(&format!("p{i}"), "ops", activity)
        })
        .collect();
    out.extend((0..4).map(|i| session(&format!("w{i}"), "api", Activity::Working)));
    out
}

/// Frames each selection is held: 0.8 s at 5 fps, long enough to read the key and the panel.
const HOLD: u64 = 4;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "grid-walk",
        title: "The cursor on its grid",
        what_it_shows: "A full pier and four ships fishing while h, j, k and l are pressed in turn; the key just \
            pressed is named at the top of the screen.",
        check: &[
            "l and h keep to one row, and l goes round from its east end to its west end",
            "the lighthouse is a stop in the second row",
            "j and k go one row down or up, to the ship nearest the column the run began in",
            "k then j, and j then k, always come back to the ship they started on, also when the row above or below has no ship in that column",
            "three k and then three j visit the same three cells in the reverse order, the going round from the first row to the last included",
            "from the last row j goes round to the first",
        ],
        fps: 5,
        scale: 1,
        frames: walk_frames,
    }]
}

/// Plays the story, handing each frame to `each` with what is selected in it.
fn walk_story(mut each: impl FnMut(&Selection, RgbFrame)) {
    let view = fleet_view(harbour());
    let mut composer: Composer = warmed(&view);
    let mut selection = Selection::default();
    selection.ensure(&view);
    let mut t_ms = WARM_MS;
    for step in 0..=KEYS.len() {
        let key = step.checked_sub(1).map(|i| KEYS[i]);
        if let Some((_, dir)) = key
            && let Some(lamp) = composer.lighthouse()
        {
            selection.walk(dir, composer.berths(), composer.unberthed(), lamp);
        }
        let notices: Vec<String> = key
            .map(|k| format!("pressed {}", k.0))
            .into_iter()
            .collect();
        for _ in 0..HOLD {
            composer.select_lighthouse(selection.on_lighthouse());
            let input = ComposeInput {
                view: &view,
                selected: selection.get(),
                rename: None,
                notices: &notices,
                now_ms: NOW_MS + t_ms - WARM_MS,
                offset_at: &|_| 0,
                t_ms,
                sea_ice: SeaIce::Auto,
            };
            let frame = composer.compose(&input, COLS, ROWS, Caps::default());
            each(&selection, raster(&frame, CELL.0, CELL.1));
            t_ms += 200;
        }
    }
}

/// The story as gallery frames.
fn walk_frames() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    walk_story(|_, frame| out.push(frame));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_story_returns_to_where_each_vertical_run_began() {
        let mut held = Vec::new();
        walk_story(|s, _| held.push(s.get().map_or("lighthouse", |id| id).to_string()));
        let chosen: Vec<&str> = held.iter().step_by(4).map(String::as_str).collect();
        assert_eq!(held.len(), 68);
        // Before any key, then k and j: up to the lighthouse and back to p2, though p2 and the
        // lighthouse stand in different columns.
        assert_eq!(chosen[..3], ["p2", "lighthouse", "p2"]);
        // j to the fishing row, k back, l along the row, then k and j: p4 to p1 and back.
        assert_eq!(chosen[3..8], ["w3", "p2", "p4", "p1", "p4"]);
        // h goes back along the row; j, j round to the lighthouse.
        assert_eq!(chosen[8..11], ["p2", "w3", "lighthouse"]);
        // Three k and three j retrace the same three cells.
        assert_eq!(
            chosen[11..],
            ["w3", "p2", "lighthouse", "p2", "w3", "lighthouse"]
        );
    }
}
