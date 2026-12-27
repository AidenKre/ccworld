//! Gallery entry for the whole harbour with every effect on at once, for the README.
//!
//! Must not know: how the bench times frames.

use super::raster::composed;
use super::{Entry, RgbFrame};
use crate::bench::full::full_fleet;
use crate::model::types::{Activity, FleetView};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;

/// Window size in cells: the smallest window the harbour fills.
const COLS: u16 = 136;
/// Window height in cells.
const ROWS: u16 = 40;
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 8);
/// The wall clock of the fleet, in milliseconds since the epoch.
pub(super) const NOW_MS: u64 = 1_700_000_000_000;
/// Milliseconds between frames: the main loop's five a second.
const FRAME_MS: u64 = 200;
/// Frames composed before the recorded ones, while the fleet sails in.
const WARM_FRAMES: u64 = 30;
/// Frames recorded: 8 s.
const FRAMES: u64 = 40;
/// The working ship that rests, done, so that every state is on show.
const DONE: usize = 3;
/// The frozen ship that lies anchored instead.
const ANCHORED: usize = 8;

/// The full fleet with one working ship done and one frozen ship anchored.
pub(super) fn fleet(arrived: bool) -> FleetView {
    let mut view = full_fleet(NOW_MS, arrived);
    view.ships[DONE].activity = Activity::Done {
        since_ms: NOW_MS - 60_000,
    };
    view.ships[DONE].subagents = 0;
    view.ships[ANCHORED].activity = Activity::Anchored {
        since_ms: NOW_MS - 600_000,
    };
    view
}

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "harbour-everything",
            title: "Harbour with everything on",
            what_it_shows: "The whole harbour in the smallest window, 136 x 40, with every \
                effect at once: three ships working with a heavy catch and dories out, two on \
                fire, two frozen in the ice, one done, one anchored and three blocked at the \
                pier, one of them arriving under the spotlight. Eight seconds at five frames a \
                second.",
            check: &[
                "every state reads at a glance: working, blocked, done, anchored, burning and frozen",
                "the spotlight is on a blocked ship only",
                "the island is small, and the stopped ships round it stand well clear of the working ones",
                "catch, dories, fire and ice do not hide the pier; each label stays in one place under \
                    its ship, over whatever lies there, on two lines when one will not do",
                "a ship with dories out says how many agents it has at the end of its label",
                "the picture is calm enough to leave on all day",
            ],
            fps: 5,
            scale: 1,
            frames,
        },
        Entry {
            name: "window-137x43",
            title: "A window a little bigger than the smallest",
            what_it_shows: "The same full harbour in a 137 x 43 window: the picture fills every \
                cell, with the top bar on the first row and the panel's frame and key hint on \
                the last one. Eight seconds at five frames a second.",
            check: &[
                "no black border anywhere: the sea and sky reach all four edges",
                "the top bar is on the very first row and spans the whole width",
                "the panel's bottom border with the key hint is on the very last row",
                "the island and the ships are the size they are in the smallest window",
                "the labels stay under their ships' slots, none runs off the right edge, and none \
                    moves",
            ],
            fps: 5,
            scale: 1,
            frames: frames_137,
        },
        Entry {
            name: "window-272x80",
            title: "A big window with the harbour zoomed out",
            what_it_shows: "The same full harbour in a 272 x 80 window: the island and ships \
                keep their size in cells, so the window shows twice the sea on every side. \
                Eight seconds at five frames a second.",
            check: &[
                "the sea, sky and aurora fill the whole window to every edge",
                "the top bar and the panel (with its bottom border on the last row) span the full width",
                "the ships and their labels are not larger than in the smallest window",
                "the stopped ships still lie beside the island; the extra sea is empty",
                "the picture is calm enough to leave on all day",
            ],
            fps: 5,
            scale: 1,
            frames: frames_272,
        },
    ]
}

/// The fleet of a story, in a window `size` cells big.
fn frames_at(size: (u16, u16)) -> Vec<RgbFrame> {
    let (before, after) = (fleet(false), fleet(true));
    let mut composer = Composer::new();
    let mut shot = |i: u64| {
        let t_ms = i * FRAME_MS;
        let input = ComposeInput {
            view: if i < WARM_FRAMES { &before } else { &after },
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        let frame = composer.compose(&input, size.0, size.1);
        composed(&mut composer, &frame, CELL.0, CELL.1)
    };
    (0..WARM_FRAMES).for_each(|i| drop(shot(i)));
    (WARM_FRAMES..WARM_FRAMES + FRAMES).map(shot).collect()
}

/// The fleet in the smallest window.
fn frames() -> Vec<RgbFrame> {
    frames_at((COLS, ROWS))
}

/// The fleet in a 137 x 43 window.
fn frames_137() -> Vec<RgbFrame> {
    frames_at((137, 43))
}

/// The fleet in a 272 x 80 window.
fn frames_272() -> Vec<RgbFrame> {
    frames_at((272, 80))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::full::VOYAGER;

    #[test]
    fn the_harbour_shows_every_state() {
        let view = fleet(true);
        let n = |f: fn(&Activity) -> bool| view.ships.iter().filter(|s| f(&s.activity)).count();
        assert_eq!(n(|a| matches!(a, Activity::Working)), 3);
        assert_eq!(n(|a| matches!(a, Activity::Done { .. })), 1);
        assert_eq!(n(|a| matches!(a, Activity::Anchored { .. })), 1);
        assert_eq!(n(|a| matches!(a, Activity::Error { .. })), 2);
        assert_eq!(n(|a| matches!(a, Activity::Limited { .. })), 2);
        assert_eq!(n(|a| matches!(a, Activity::Blocked { .. })), 3);
        assert_eq!(view.ships[DONE].subagents, 0);
        assert!(matches!(
            fleet(false).ships[VOYAGER].activity,
            Activity::Working
        ));
    }

    #[test]
    fn the_resting_ships_began_resting_a_minute_and_ten_minutes_ago() {
        let view = fleet(true);
        assert_eq!(
            view.ships[DONE].activity,
            Activity::Done {
                since_ms: NOW_MS - 60_000
            }
        );
        assert_eq!(
            view.ships[ANCHORED].activity,
            Activity::Anchored {
                since_ms: NOW_MS - 600_000
            }
        );
    }

    /// FNV-1a 64 of a frame's pixels.
    fn hash(f: &RgbFrame) -> u64 {
        f.px.iter()
            .flat_map(|p| [p.r, p.g, p.b])
            .fold(0xcbf2_9ce4_8422_2325, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            })
    }

    #[test]
    fn the_first_middle_and_last_frames_are_pinned() {
        let all = frames();
        let got = [hash(&all[0]), hash(&all[20]), hash(&all[39])];
        assert_eq!(
            got,
            [
                10_544_159_427_468_008_211,
                5_327_111_602_317_260_170,
                14_222_453_537_398_582_866
            ]
        );
    }

    #[test]
    fn eight_seconds_of_frames_that_move() {
        let all = frames();
        assert_eq!(all.len(), 40);
        assert_eq!(
            (all[0].width, all[0].height),
            (COLS * CELL.0, ROWS * CELL.1)
        );
        assert_ne!(all[0], all[20], "the harbour moves");
    }

    #[test]
    fn the_window_entries_are_pictures_of_their_whole_window() {
        let (a, b) = (frames_137(), frames_272());
        assert_eq!((a.len(), b.len()), (40, 40));
        assert_eq!((a[0].width, a[0].height), (137 * CELL.0, 43 * CELL.1));
        assert_eq!((b[0].width, b[0].height), (272 * CELL.0, 80 * CELL.1));
        assert_ne!(a[0], a[20], "the harbour moves");
    }
}
