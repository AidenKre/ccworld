//! Gallery entry for the whole harbour with every effect on at once, for the README.
//!
//! Must not know: how the bench times frames.

use ccworld_term::Caps;

use super::{Entry, RgbFrame, raster};
use crate::bench::full::full_fleet;
use crate::model::types::{Activity, FleetView};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};

/// Window size in cells: the fine picture.
const COLS: u16 = 272;
/// Window height in cells.
const ROWS: u16 = 80;
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 8);
/// The wall clock of the fleet, in milliseconds since the epoch.
const NOW_MS: u64 = 1_700_000_000_000;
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

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "harbour-everything",
        title: "Harbour with everything on",
        what_it_shows: "The whole harbour at the fine size with every effect at once: three \
            ships working with a heavy catch and dories out, two on fire, two frozen in the \
            ice, one done, one anchored and three blocked at the pier, one of them arriving \
            under the spotlight. Eight seconds at five frames a second.",
        check: &[
            "every state reads at a glance: working, blocked, done, anchored, burning and frozen",
            "the spotlight is on a blocked ship only",
            "the island is small, and the stopped ships round it stand well clear of the working ones",
            "catch, dories, fire and ice do not hide labels or the pier",
            "a ship with dories out says how many agents it has at the end of its label",
            "the picture is calm enough to leave on all day",
        ],
        fps: 5,
        scale: 1,
        frames,
    }]
}

/// The full fleet with one working ship done and one frozen ship anchored.
fn fleet(arrived: bool) -> FleetView {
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

/// Eight seconds of the harbour, the last blocked ship sailing to the pier.
fn frames() -> Vec<RgbFrame> {
    let (before, after) = (fleet(false), fleet(true));
    let caps = Caps { text_scale: true };
    let offset: &dyn Fn(u64) -> i32 = &|_| 0;
    let mut composer = Composer::new();
    let mut shot = |i: u64| {
        let t_ms = i * FRAME_MS;
        let input = ComposeInput {
            view: if i < WARM_FRAMES { &before } else { &after },
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms,
            offset_at: offset,
            t_ms,
            sea_ice: SeaIce::Auto,
        };
        composer.compose(&input, COLS, ROWS, caps)
    };
    (0..WARM_FRAMES).for_each(|i| drop(shot(i)));
    (WARM_FRAMES..WARM_FRAMES + FRAMES)
        .map(|i| raster(&shot(i), CELL.0, CELL.1))
        .collect()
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
                16_198_383_048_158_255_805,
                10_999_072_662_433_778_393,
                12_385_676_637_145_967_437
            ]
        );
    }

    #[test]
    fn eight_seconds_of_fine_frames_that_move() {
        let all = frames();
        assert_eq!(all.len(), 40);
        assert_eq!(
            (all[0].width, all[0].height),
            (COLS * CELL.0, ROWS * CELL.1)
        );
        assert_ne!(all[0], all[20], "the harbour moves");
    }
}
