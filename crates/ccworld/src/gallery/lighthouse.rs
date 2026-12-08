//! The gallery entry for picking and pressing the lighthouse: the selection moves from a ship on
//! to it, it is pressed, the ring leaves the lamp and the status line says what happened.
//!
//! Must not know: how the frame is drawn, or how the keeper is opened.

use ccworld_term::{Caps, Frame, Outcome};

use super::compose::{CELL, COLS, FPS, NOW_MS, ROWS, WARM_MS, fleet, session, warmed};
use super::{Entry, RgbFrame, raster};
use crate::app::state::keeper_line;
use crate::model::types::{Activity, FleetView};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};

/// The frame at which the selection goes from a ship to the lighthouse.
const SELECT: u64 = 6;
/// The frame at which the lighthouse is pressed.
const PRESS: u64 = 14;
/// The frame at which the answer arrives and its line shows.
const ANSWER: u64 = PRESS + 2;
/// Frames in all.
const FRAMES: u64 = PRESS + 12;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "lighthouse-press",
        title: "Lighthouse press",
        what_it_shows: "The whole screen at the coarse size while the selection goes from a \
            ship to the lighthouse, the lighthouse is pressed and the keeper's tab is opened.",
        check: &[
            "the corners leave the ship and sit round the lighthouse, tower and lantern inside",
            "the panel then names the lighthouse and says Enter opens the keeper",
            "one ring of light leaves the lamp, widens and fades away",
            "keeper opened appears at the right of the top row just after the press",
        ],
        fps: 5,
        scale: 1,
        frames,
    }]
}

/// Three ships at work and at rest.
fn view() -> FleetView {
    fleet(vec![
        session("api", "opus", Activity::Working),
        session("web", "haiku", Activity::Working),
        session(
            "docs",
            "sonnet",
            Activity::Anchored {
                since_ms: NOW_MS - 600_000,
            },
        ),
    ])
}

/// Frame `i` of the story, over a composer that has drawn the ones before it.
fn story(composer: &mut Composer, view: &FleetView, i: u64) -> Frame {
    let t = i * 1000 / FPS;
    composer.select_lighthouse(i >= SELECT);
    if i == PRESS {
        composer.press_lighthouse(WARM_MS + t);
    }
    let said = [keeper_line(&Ok(Outcome::Opened))];
    let input = ComposeInput {
        view,
        selected: (i < SELECT).then_some("api"),
        rename: None,
        notices: if i >= ANSWER { &said } else { &[] },
        now_ms: NOW_MS + t,
        offset_at: &|_| 0,
        t_ms: WARM_MS + t,
        sea_ice: SeaIce::Auto,
    };
    composer.compose(&input, COLS, ROWS, Caps::default())
}

/// The whole story.
fn frames() -> Vec<RgbFrame> {
    let view = view();
    let mut composer = warmed(&view);
    (0..FRAMES)
        .map(|i| raster(&story(&mut composer, &view, i), CELL.0, CELL.1))
        .collect()
}

#[cfg(test)]
mod tests {
    use ccworld_term::Cell;

    use super::*;
    use crate::gallery::registry;

    fn row(f: &Frame, r: u16) -> String {
        (0..f.cols())
            .filter_map(|c| match f.get(c, r) {
                Some(Cell::Glyph { ch, .. }) => Some(ch),
                _ => None,
            })
            .collect()
    }

    /// The columns of the selection's top left corners.
    fn corners(f: &Frame) -> Vec<(u16, u16)> {
        (0..f.rows())
            .flat_map(|r| (0..f.cols()).map(move |c| (c, r)))
            .filter(|&(c, r)| matches!(f.get(c, r), Some(Cell::Glyph { ch: '┌', .. })))
            .collect()
    }

    #[test]
    fn the_gallery_has_the_entry() {
        let found = registry()
            .into_iter()
            .find(|e| e.name == "lighthouse-press");
        let e = found.expect("registered");
        assert_eq!(u64::from(e.fps), FPS);
        assert_eq!((e.frames)().len(), usize::try_from(FRAMES).unwrap_or(0));
    }

    #[test]
    fn the_corners_move_to_the_lighthouse_and_the_line_follows_the_press() {
        let view = view();
        let mut composer = warmed(&view);
        let story: Vec<Frame> = (0..FRAMES)
            .map(|i| story(&mut composer, &view, i))
            .collect();
        let at = |i: u64| &story[usize::try_from(i).unwrap_or(0)];
        assert_ne!(corners(at(0)), [(65, 13)]);
        assert_eq!(corners(at(0)).len(), 1);
        assert_eq!(corners(at(SELECT)), [(65, 13)]);
        assert!(row(at(SELECT - 1), 38).contains("Enter: switch to it"));
        assert!(row(at(SELECT), 38).contains("Enter: open the keeper"));
        assert!(!row(at(ANSWER - 1), 0).contains("keeper opened"));
        assert!(row(at(ANSWER), 0).contains("keeper opened"));
    }
}
