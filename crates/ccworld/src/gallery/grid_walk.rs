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
use crate::ui::text::LocalTime;

/// The keys pressed, in order; `None` is `L`.
const KEYS: [(char, Option<Dir>); 20] = [
    ('k', Some(Dir::Up)),
    ('j', Some(Dir::Down)),
    ('l', Some(Dir::Right)),
    ('k', Some(Dir::Up)),
    ('j', Some(Dir::Down)),
    ('h', Some(Dir::Left)),
    ('l', Some(Dir::Right)),
    ('l', Some(Dir::Right)),
    ('j', Some(Dir::Down)),
    ('j', Some(Dir::Down)),
    ('h', Some(Dir::Left)),
    ('h', Some(Dir::Left)),
    ('h', Some(Dir::Left)),
    ('j', Some(Dir::Down)),
    ('h', Some(Dir::Left)),
    ('k', Some(Dir::Up)),
    ('L', None),
    ('L', None),
    ('L', None),
    ('h', Some(Dir::Left)),
];

/// A full harbour: eight blocked ships, four at the wooden docks and four waiting offshore,
/// `p2` waiting longest so that the walk starts on it, and four working ones out fishing.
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
        what_it_shows: "Four blocked ships at the wooden docks, four waiting offshore and four fishing while h, j, k, l and then L \
            are pressed in turn; the key just pressed is named at the top of the screen.",
        check: &[
            "each key goes to the nearest ship drawn that way, judged by eye on the screen, not by rows",
            "the lighthouse is never a stop of the walk",
            "the opposite key goes by the picture too: k then j at the start goes up to the ship above and down to the one below it",
            "a key with no ship that way comes round from the far edge: the first j at the bottom goes to a ship higher up",
            "three h cross from the east side of the harbour towards the west",
            "L selects the lighthouse and L again goes back; h from it then goes to a ship west of it",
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
            match dir {
                Some(dir) => {
                    let (ghost, lamp) = (composer.unberthed(), composer.lighthouse());
                    selection.step_dir(dir, composer.positions(), ghost, lamp);
                }
                None => selection.toggle_lighthouse(),
            }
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
                local: LocalTime::utc(),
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
    fn the_story_follows_the_picture_and_comes_round_at_the_edges() {
        let mut held = Vec::new();
        walk_story(|s, _| held.push(s.get().map_or("lighthouse", |id| id).to_string()));
        let chosen: Vec<&str> = held.iter().step_by(4).map(String::as_str).collect();
        assert_eq!(held.len(), 84);
        // Before any key, then k and j: up to p0, and down to the ship below it, p2.
        assert_eq!(chosen[..3], ["p2", "p0", "p2"]);
        // l east to p3, k and j up to p1 and back down, h and l to p2 and back.
        assert_eq!(chosen[3..8], ["p3", "p1", "p3", "p2", "p3"]);
        // l out to the south fishing ship, then j twice: round to the one above and down again.
        assert_eq!(chosen[8..11], ["w3", "w0", "w3"]);
        // h three times back over the harbour, then j, h and k; never the lighthouse.
        assert_eq!(chosen[11..17], ["p3", "p2", "w1", "w2", "w0", "p7"]);
        assert!(!held[..68].iter().any(|h| h == "lighthouse"));
        // L to the lighthouse, L back to p7, L again, then h goes west from the lamp.
        assert_eq!(chosen[17..], ["lighthouse", "p7", "lighthouse", "p0"]);
    }
}
