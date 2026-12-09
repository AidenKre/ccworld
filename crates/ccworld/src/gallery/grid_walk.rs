//! The walk keys pressed one after another over a full harbour, with the key named on screen.
//!
//! Must not know: files, terminals.

use ccworld_term::Caps;

use super::voyage::{CELL, COLS, NOW_MS, ROWS, WARM_MS, fleet_view, twelve, warmed};
use super::{Entry, RgbFrame, raster};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::select::{Dir, Selection};

/// The keys pressed, in order.
const KEYS: [(char, Dir); 14] = [
    ('k', Dir::Up),
    ('l', Dir::Right),
    ('l', Dir::Right),
    ('l', Dir::Right),
    ('l', Dir::Right),
    ('l', Dir::Right),
    ('h', Dir::Left),
    ('k', Dir::Up),
    ('l', Dir::Right),
    ('k', Dir::Up),
    ('j', Dir::Down),
    ('j', Dir::Down),
    ('j', Dir::Down),
    ('j', Dir::Down),
];

/// Frames each selection is held: 0.8 s at 5 fps, long enough to read the key and the panel.
const HOLD: u64 = 4;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "grid-walk",
        title: "The cursor on its grid",
        what_it_shows: "A full harbour while h, j, k and l are pressed in turn; the key just \
            pressed is named at the top of the screen.",
        check: &[
            "l and h keep to one row, and l goes round from its east end to its west end",
            "the lighthouse is a stop in the second row",
            "j and k go one row down or up, to the ship nearest above or below",
            "from the last row j goes round to the first",
        ],
        fps: 5,
        scale: 1,
        frames: walk_frames,
    }]
}

/// Plays the story, handing each frame to `each` with what is selected in it.
fn walk_story(mut each: impl FnMut(&Selection, RgbFrame)) {
    let view = fleet_view(twelve());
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
    fn the_story_goes_round_a_row_and_crosses_the_lighthouse() {
        let mut held = Vec::new();
        walk_story(|s, _| held.push(s.get().map_or("lighthouse", |id| id).to_string()));
        let chosen: Vec<&str> = held.iter().step_by(4).map(String::as_str).collect();
        assert_eq!(held.len(), 60);
        let row = [
            "lighthouse",
            "b2",
            "w0",
            "w2",
            "lighthouse",
            "b2",
            "lighthouse",
        ];
        assert_eq!(chosen[0], "b3");
        // k, then l round the second row and h back.
        assert_eq!(chosen[1..8], row);
        // Up to the first row and along it, up round to the last, then down row by row.
        let rest = ["a2", "a4", "a3", "a0", "lighthouse", "b3", "a1"];
        assert_eq!(chosen[8..], rest);
    }
}
