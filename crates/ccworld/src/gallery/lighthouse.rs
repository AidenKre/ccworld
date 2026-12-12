//! The gallery entries for the lighthouse: picking and pressing it (`L` moves the selection from
//! a ship on to it, Enter opens the keeper, the ring leaves the lamp and the status line says
//! what happened, `L` again goes back to the ship), and the keeper's session shown by it rather
//! than as a ship.
//!
//! Must not know: how the frame is drawn, or how the keeper is opened.

use crate::ui::text::LocalTime;
use ccworld_term::{Frame, Outcome};

use super::compose::{CELL, COLS, FPS, NOW_MS, ROWS, WARM_MS, fleet, session, warmed};
use super::{Entry, RgbFrame, raster};
use crate::app::state::keeper_line;
use crate::model::types::{Activity, BlockReason, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};

/// The frame at which `L` sends the selection from a ship to the lighthouse.
const SELECT: u64 = 6;
/// The frame at which Enter, on the lighthouse, opens the keeper.
const PRESS: u64 = 14;
/// The frame at which the answer arrives and its line shows.
const ANSWER: u64 = PRESS + 2;
/// The frame at which `L` again sends the selection back to the ship.
const BACK: u64 = PRESS + 10;
/// Frames in all.
const FRAMES: u64 = BACK + 4;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "lighthouse-press",
            title: "Lighthouse press",
            what_it_shows: "The whole screen at the coarse size while L selects the lighthouse, \
            Enter opens the keeper's tab there and L again goes back to the ship; the key just \
            pressed is named in the top bar.",
            check: &[
                "pressed L appears, and the thin orange marker leaves the ship and sits round the \
                lighthouse, tower and lantern inside, close to the tower and centred on it, with no \
                stray dot by a corner",
                "the panel then names the lighthouse and says Enter opens the keeper",
                "pressed Enter appears, and one ring of light leaves the lamp, widens and fades away",
                "keeper opened appears at the left of a row of its own under the top bar",
                "pressed L appears again and the marker goes back to the ship, which the panel names",
            ],
            fps: 5,
            scale: 1,
            frames,
        },
        Entry {
            name: "lighthouse-keeper",
            title: "Keeper by the lighthouse",
            what_it_shows: "The whole screen at the coarse size while the keeper runs: it works, \
            then waits for an approval, then Tab selects the lighthouse.",
            check: &[
                "three ships and no fourth: the keeper has no ship, berth or ship label",
                "keeper 2.4k/min sits on a shaded band across the middle of the island, under the \
                tower and clear of the lamp",
                "it turns to keeper permission 2m in the alert colour and 1 need you lights up",
                "the top bar says 3 sessions throughout, and its rate includes the keeper's",
                "the marker then sits round the lighthouse and the panel says what the keeper waits for",
            ],
            fps: 5,
            scale: 1,
            frames: keeper_frames,
        },
    ]
}

/// The frame at which the keeper starts waiting for an approval.
const ASKS: u64 = 8;
/// The frame at which Tab selects the lighthouse.
const TAB: u64 = 16;
/// Frames of the keeper's story in all.
const KEEPER_FRAMES: u64 = 24;

/// [`view`] with the keeper working, or from frame [`ASKS`] on asking to send.
fn keeper_view(i: u64) -> FleetView {
    let activity = if i < ASKS {
        Activity::Working
    } else {
        Activity::Blocked {
            reason: BlockReason::Permission {
                tool: "SendMessage".to_string(),
            },
            since_ms: NOW_MS - 120_000,
        }
    };
    let keeper = Session {
        doing: Some("SendMessage to api".to_string()),
        ..session("keeper", "sonnet", activity)
    };
    FleetView {
        keeper: Some(keeper),
        ..view()
    }
}

/// Frame `i` of the keeper's story, over a composer that has drawn the ones before it.
fn keeper_story(composer: &mut Composer, i: u64) -> Frame {
    let t = i * 1000 / FPS;
    let view = keeper_view(i);
    composer.select_lighthouse(i >= TAB);
    let input = ComposeInput {
        view: &view,
        selected: (i < TAB).then_some("api"),
        rename: None,
        notices: &[],
        now_ms: NOW_MS + t,
        local: LocalTime::utc(),
        t_ms: WARM_MS + t,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
    };
    composer.compose(&input, COLS, ROWS)
}

/// The whole keeper story.
fn keeper_frames() -> Vec<RgbFrame> {
    let mut composer = warmed(&keeper_view(0));
    (0..KEEPER_FRAMES)
        .map(|i| raster(&keeper_story(&mut composer, i), CELL.0, CELL.1))
        .collect()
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
    let on_lamp = (SELECT..BACK).contains(&i);
    composer.select_lighthouse(on_lamp);
    if i == PRESS {
        composer.press_lighthouse(WARM_MS + t);
    }
    composer.say_keeper((i >= ANSWER).then(|| keeper_line(&Ok(Outcome::Opened))));
    let notices: Vec<String> = match i {
        SELECT..PRESS | BACK.. => Some("pressed L"),
        PRESS..BACK => Some("pressed Enter"),
        _ => None,
    }
    .map(str::to_owned)
    .into_iter()
    .collect();
    let input = ComposeInput {
        view,
        selected: (!on_lamp).then_some("api"),
        rename: None,
        notices: &notices,
        now_ms: NOW_MS + t,
        local: LocalTime::utc(),
        t_ms: WARM_MS + t,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
    };
    composer.compose(&input, COLS, ROWS)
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
    use crate::ui::marker::Marker;

    fn row(f: &Frame, r: u16) -> String {
        (0..f.cols())
            .filter_map(|c| match f.get(c, r) {
                Some(Cell::Glyph { ch, .. }) => Some(ch),
                _ => None,
            })
            .collect()
    }

    /// Whether `m` is a marker centred on the lamp at column `lamp` of the picture.
    fn on_lamp(m: Option<Marker>, lamp: i32) -> bool {
        m.is_some_and(|m| m.outer.x0 + m.outer.x1 == 2 * lamp)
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
    fn the_marker_moves_to_the_lighthouse_and_the_line_follows_the_press() {
        let view = view();
        let mut composer = warmed(&view);
        let (story, marks): (Vec<Frame>, Vec<Option<Marker>>) = (0..FRAMES)
            .map(|i| (story(&mut composer, &view, i), composer.marker()))
            .unzip();
        let lamp = composer.lighthouse().expect("the lamp").0;
        let at = |i: u64| &story[usize::try_from(i).unwrap_or(0)];
        let mark = |i: u64| marks[usize::try_from(i).unwrap_or(0)];
        assert!(mark(0).is_some());
        assert!(!on_lamp(mark(0), lamp));
        assert!(on_lamp(mark(SELECT), lamp));
        assert!(row(at(SELECT - 1), 38).contains("Enter: switch to it"));
        assert!(row(at(SELECT), 38).contains("Enter: open the keeper"));
        assert!(!row(at(ANSWER - 1), 1).contains("keeper opened"));
        assert!(row(at(ANSWER), 1).contains("keeper opened"));
        assert!(!row(at(SELECT - 1), 0).contains("pressed"));
        assert!(row(at(SELECT), 0).contains("pressed L"));
        assert!(row(at(PRESS), 0).contains("pressed Enter"));
        assert!(row(at(BACK), 0).contains("pressed L"));
        assert!(on_lamp(mark(BACK - 1), lamp));
        assert!(mark(BACK).is_some() && !on_lamp(mark(BACK), lamp));
        assert!(row(at(BACK), 38).contains("Enter: switch to it"));
    }

    #[test]
    fn the_keeper_is_labelled_by_the_lighthouse_and_asks_through_it() {
        let mut composer = warmed(&keeper_view(0));
        let (story, marks): (Vec<Frame>, Vec<Option<Marker>>) = (0..KEEPER_FRAMES)
            .map(|i| (keeper_story(&mut composer, i), composer.marker()))
            .unzip();
        let lamp = composer.lighthouse().expect("the lamp").0;
        let at = |i: u64| &story[usize::try_from(i).unwrap_or(0)];
        let rows = |f: &Frame| (1..36).map(|r| row(f, r)).collect::<Vec<_>>().join("\n");
        assert!(rows(at(0)).contains("keeper 2.4k/min"), "{}", rows(at(0)));
        assert!(rows(at(ASKS)).contains("keeper permission 2m"));
        assert!(row(at(0), 0).contains("3 sessions") && row(at(0), 0).contains("0 need you"));
        assert!(row(at(ASKS), 0).contains("3 sessions · 9.6k/min · 1 need you"));
        assert!(on_lamp(marks[usize::try_from(TAB).unwrap_or(0)], lamp));
        assert!(
            row(at(TAB), 37).contains("SendMessage"),
            "{}",
            row(at(TAB), 37)
        );
        let found = registry()
            .into_iter()
            .find(|e| e.name == "lighthouse-keeper");
        let frames = (found.expect("registered").frames)();
        assert_eq!(frames.len(), usize::try_from(KEEPER_FRAMES).unwrap_or(0));
    }
}
