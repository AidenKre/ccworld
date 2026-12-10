//! The walk keys pressed one after another over a full harbour, with the key named on screen.
//!
//! Must not know: files, terminals.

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
        title: "The cursor walk",
        what_it_shows: "A full pier and four ships fishing while h, j, k and l are pressed in turn; the key just \
            pressed is named at the top of the screen.",
        check: &[
            "each key goes to the nearest ship drawn that way, judged by eye on the screen, not by rows",
            "the lighthouse is never a stop of the walk",
            "k then j, j then k, and l, k, j, h each come back to the ship they started on",
            "a key with no ship that way comes round from the far edge: j at the bottom goes to a ship at the top",
            "three k after coming round retrace the way down, and three j go down and round again",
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
        if let Some((_, dir)) = key {
            selection.step_dir(dir, composer.positions(), composer.unberthed());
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
                ice_start: 0,
            };
            let frame = composer.compose(&input, COLS, ROWS);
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
    fn the_story_goes_back_the_way_each_run_came_and_comes_round_at_the_edges() {
        let mut held = Vec::new();
        walk_story(|s, _| held.push(s.get().map_or("lighthouse", |id| id).to_string()));
        let chosen: Vec<&str> = held.iter().step_by(4).map(String::as_str).collect();
        assert_eq!(held.len(), 68);
        // Before any key, then k and j: up to p1 and back to p2.
        assert_eq!(chosen[..3], ["p2", "p1", "p2"]);
        // j down to a fishing ship, k back, l to p4, then k and j: p4 to p1 and back.
        assert_eq!(chosen[3..8], ["w3", "p2", "p4", "p1", "p4"]);
        // h goes back to p2, where l came from; j to the fishing ship, j round to the top.
        assert_eq!(chosen[8..11], ["p2", "w3", "w0"]);
        // Three k retrace the way down and on, three j go down and round again; the lighthouse
        // is never among them.
        assert_eq!(chosen[11..], ["w3", "p2", "p1", "p2", "w3", "w0"]);
        assert!(!held.iter().any(|h| h == "lighthouse"));
    }
}
