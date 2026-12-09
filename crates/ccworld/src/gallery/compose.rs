//! The gallery entries for the composed frame: the whole coarse screen as the terminal gets it,
//! with one session going through its states and the selection moving across ships.
//!
//! Must not know: how the frames become a GIF, or where sessions come from.

use std::path::PathBuf;

use ccworld_term::{Caps, Frame};

use super::{Entry, RgbFrame, raster};
use crate::model::types::{Activity, BlockReason, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};

/// Window size of every frame, in cells: the coarse picture.
pub(super) const COLS: u16 = 136;
/// Window height in cells.
pub(super) const ROWS: u16 = 40;
/// Pixels per cell, across and down; even and a multiple of four so octants divide evenly.
pub(super) const CELL: (u16, u16) = (6, 8);
/// The clock all frames start from, in milliseconds.
pub(super) const NOW_MS: u64 = 1_700_006_400_000;
/// The animation clock of the first frame. The fleet is composed every 200 ms from 0 off the
/// record first, so its ships have sailed in and lie in their slots.
pub(super) const WARM_MS: u64 = 6_000;
/// Frames per second: the main loop's rate.
pub(super) const FPS: u64 = 5;
/// Frames each selection lasts.
const HOLD: u64 = 24;
/// Frames each state of the api story lasts: 5.6 s at 5 fps, past the longest voyage of 5 s.
pub(super) const STATE_HOLD: u64 = 28;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "frame-states",
            title: "Frame states",
            what_it_shows: "The whole screen at the coarse size while one session, api, goes \
                Working, Blocked, Done and Anchored, with the top bar, its label and the panel \
                following it.",
            check: &[
                "the api ship moves between the fishing grounds, the pier and the anchorage as its state changes",
                "its label sits beside the hull and its wording changes with each state",
                "the top bar counts the sessions and shows one that needs you while api is blocked or done, and zero once it is anchored",
                "the selection frame stays round api, whole and pulsing, and the spotlight lights it only while it is blocked",
                "the panel at the bottom names api and its state, and nothing is drawn over the top bar",
            ],
            fps: 5,
            scale: 1,
            frames: states,
        },
        Entry {
            name: "frame-selection",
            title: "Frame selection",
            what_it_shows: "The whole screen at the coarse size while the selection moves from \
                one ship to the next, four ships in all.",
            check: &[
                "a bright frame jumps from ship to ship, one at a time, never two at once, and each ship's name is lit in the frame's colour",
                "the frame is a thin amber line on a dark edge that reads on the dark water and on the snow, and it brightens and dims slowly, a step about every four frames",
                "the frame holds the whole of each ship; the first ship has three dories out and its frame is the widest",
                "no label, the bar or the panel cuts the frame, and the ship's flag, lanterns and fire stay inside it",
                "the panel at the bottom changes to the selected session each time",
                "the three rigs, ship, sloop and brig, are told apart at a glance",
            ],
            fps: 5,
            scale: 1,
            frames: selection,
        },
    ]
}

/// A session with a model and an activity.
pub(super) fn session(id: &str, model: &str, activity: Activity) -> Session {
    Session {
        id: id.to_string(),
        pid: 1,
        cwd: PathBuf::from("work"),
        name: id.to_string(),
        activity,
        model: Some(model.to_string()),
        branch: Some("main".to_string()),
        context: None,
        tokens_per_sec: 40,
        subagents: 0,
        turn_started_ms: None,
        doing: Some("the tests".to_string()),
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
    }
}

/// The composed frame for `view` with `selected`, at frame number `i` of the story: `i`
/// fifths of a second after `NOW_MS`, on the animation clock from `WARM_MS`.
fn compose(composer: &mut Composer, view: &FleetView, selected: &str, i: u64) -> Frame {
    let t = i * 1000 / FPS;
    let input = ComposeInput {
        view,
        selected: Some(selected),
        rename: None,
        notices: &[],
        now_ms: NOW_MS + t,
        offset_at: &|_| 0,
        t_ms: WARM_MS + t,
        sea_ice: SeaIce::Auto,
    };
    composer.compose(&input, COLS, ROWS, Caps::default())
}

/// A composer that has drawn `view` every 200 ms up to `WARM_MS`, so its ships lie in place.
pub(super) fn warmed(view: &FleetView) -> Composer {
    let mut composer = Composer::new();
    for t_ms in (0..WARM_MS).step_by(200) {
        let input = ComposeInput {
            view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms - WARM_MS,
            offset_at: &|_| 0,
            t_ms,
            sea_ice: SeaIce::Auto,
        };
        composer.compose(&input, COLS, ROWS, Caps::default());
    }
    composer
}

/// A fleet of `ships`.
pub(super) fn fleet(ships: Vec<Session>) -> FleetView {
    FleetView {
        total: ships.len(),
        ships,
        ..FleetView::default()
    }
}

/// The activities of api in each stage of the story, with the time it began.
fn stage(n: u64) -> Activity {
    let began = NOW_MS + n * STATE_HOLD * 200;
    match n {
        0 => Activity::Working,
        1 => Activity::Blocked {
            reason: BlockReason::Question,
            since_ms: began,
        },
        2 => Activity::Done { since_ms: began },
        _ => Activity::Anchored { since_ms: began },
    }
}

/// The fleet of the states entry at stage `n`: api in `stage(n)` among two that keep their own.
fn states_view(n: u64) -> FleetView {
    fleet(vec![
        session("api", "opus", stage(n)),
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

/// Four states of one session among two that keep their own.
fn states() -> Vec<RgbFrame> {
    let mut composer = warmed(&states_view(0));
    (0..4 * STATE_HOLD)
        .map(|i| {
            let view = states_view(i / STATE_HOLD);
            raster(&compose(&mut composer, &view, "api", i), CELL.0, CELL.1)
        })
        .collect()
}

/// The ids of the ships the selection visits, in order.
const VISITS: [&str; 4] = ["app", "web", "docs", "cli"];

/// The ship selected at frame `i` of the selection entry; each is held for half of `HOLD`.
fn visited(i: u64) -> &'static str {
    VISITS[usize::try_from(i / (HOLD / 2)).unwrap_or(0)]
}

/// Four working ships of the three rigs, in the order the selection visits them.
fn selection_fleet() -> FleetView {
    fleet(vec![
        crewed(session("app", "opus", Activity::Working)),
        session("web", "haiku", Activity::Working),
        session("docs", "sonnet", Activity::Working),
        session("cli", "opus", Activity::Working),
    ])
}

/// A session with three subagents, so three dories are out.
fn crewed(mut s: Session) -> Session {
    s.subagents = 3;
    s
}

/// The selection moving across four working ships of the three rigs.
fn selection() -> Vec<RgbFrame> {
    let view = selection_fleet();
    let mut composer = warmed(&view);
    (0..4 * HOLD / 2)
        .map(|i| {
            raster(
                &compose(&mut composer, &view, visited(i), i),
                CELL.0,
                CELL.1,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use ccworld_term::Cell;

    use super::*;

    /// The chars of one row of the composed frame.
    fn row(f: &Frame, r: u16) -> String {
        (0..f.cols())
            .filter_map(|c| match f.get(c, r) {
                Some(Cell::Glyph { ch, .. }) => Some(ch),
                _ => None,
            })
            .collect()
    }

    /// The top left cell of the selection frame, if any: the first cell drawn in a colour of
    /// its line.
    fn corner(f: &Frame) -> Option<(u16, u16)> {
        let on = |c: ccworld_term::Rgb| crate::ui::frame::LEVELS.contains(&c);
        (0..f.rows())
            .flat_map(|r| (0..f.cols()).map(move |c| (c, r)))
            .find(|&(c, r)| match f.get(c, r) {
                Some(Cell::Glyph { style, .. }) => on(style.fg) || on(style.bg),
                _ => false,
            })
    }

    fn view_at(n: u64) -> FleetView {
        fleet(vec![
            session("api", "opus", stage(n)),
            session("web", "haiku", Activity::Working),
        ])
    }

    #[test]
    fn the_story_has_every_stage_and_the_frames_are_the_window_size() {
        let frames = states();
        assert_eq!(frames.len(), usize::try_from(4 * STATE_HOLD).unwrap_or(0));
        for f in &frames {
            assert_eq!((f.width, f.height), (COLS * CELL.0, ROWS * CELL.1));
        }
        for n in 0..3 {
            let (a, b) = (
                usize::try_from(n * STATE_HOLD).unwrap_or(0),
                usize::try_from((n + 1) * STATE_HOLD).unwrap_or(0),
            );
            assert_ne!(frames[a], frames[b], "stage {n} to {}", n + 1);
        }
    }

    #[test]
    fn the_bar_and_panel_follow_the_session_through_its_states() {
        let mut c = Composer::new();
        let mut need = |n: u64| row(&compose(&mut c, &view_at(n), "api", n * STATE_HOLD), 0);
        assert!(need(0).contains("2 sessions") && !need(0).contains("1 need you"));
        assert!(need(1).contains("1 need you"), "{}", need(1));
        assert!(need(2).contains("1 need you"), "{}", need(2));
        assert!(need(3).contains("0 need you"), "{}", need(3));
        let panel = row(&compose(&mut c, &view_at(3), "api", 3 * STATE_HOLD), 37);
        assert!(panel.contains("api"), "{panel}");
    }

    #[test]
    fn the_corners_move_one_ship_at_a_time() {
        let view = fleet(
            VISITS
                .iter()
                .map(|id| session(id, "opus", Activity::Working))
                .collect(),
        );
        let mut c = warmed(&view);
        let spots: Vec<_> = VISITS
            .iter()
            .map(|id| corner(&compose(&mut c, &view, id, 0)))
            .collect();
        assert!(spots.iter().all(Option::is_some), "{spots:?}");
        for (i, a) in spots.iter().enumerate() {
            for b in &spots[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(
            selection().len(),
            usize::try_from(4 * HOLD / 2).unwrap_or(0)
        );
    }

    #[test]
    fn no_other_label_sits_between_the_corners_of_the_selected_ship() {
        let view = selection_fleet();
        let mut c = warmed(&view);
        for id in VISITS {
            let f = compose(&mut c, &view, id, 0);
            let (col, r) = corner(&f).expect("corners");
            let top: String = row(&f, r).chars().skip(col as usize).collect();
            let edge = top.split('┐').next().unwrap_or_default();
            assert!(!edge.chars().any(char::is_alphanumeric), "{id}: {edge}");
        }
    }

    #[test]
    fn the_stages_begin_when_their_hold_begins() {
        let at = |n: u64| NOW_MS + n * STATE_HOLD * 200;
        assert!(matches!(stage(0), Activity::Working));
        assert!(matches!(stage(1), Activity::Blocked { since_ms, .. } if since_ms == at(1)));
        assert!(matches!(stage(2), Activity::Done { since_ms } if since_ms == at(2)));
        assert!(matches!(stage(3), Activity::Anchored { since_ms } if since_ms == at(3)));
    }

    #[test]
    fn frame_i_is_composed_at_i_fifths_of_a_second() {
        let view = view_at(1);
        let input = ComposeInput {
            view: &view,
            selected: Some("api"),
            rename: None,
            notices: &[],
            now_ms: NOW_MS + 10_000,
            offset_at: &|_| 0,
            t_ms: WARM_MS + 10_000,
            sea_ice: SeaIce::Auto,
        };
        let want = Composer::new().compose(&input, COLS, ROWS, Caps::default());
        assert_eq!(compose(&mut Composer::new(), &view, "api", 50), want);
    }

    #[test]
    fn the_selection_visits_each_ship_for_half_a_hold() {
        let seen: Vec<&str> = (0..4 * HOLD / 2).map(visited).collect();
        let want: Vec<&str> = VISITS
            .iter()
            .flat_map(|id| std::iter::repeat_n(*id, usize::try_from(HOLD / 2).unwrap_or(0)))
            .collect();
        assert_eq!(seen, want);
    }

    #[test]
    fn the_entries_are_registered() {
        let e = entries();
        let names: Vec<&str> = e.iter().map(|x| x.name).collect();
        assert_eq!(names, ["frame-states", "frame-selection"]);
        let all = crate::gallery::registry();
        assert!(all.iter().any(|x| x.name == "frame-states"));
        assert!(all.iter().any(|x| x.name == "frame-selection"));
        assert!(!all.iter().any(|x| x.name == "text-composer-states"));
    }
}
