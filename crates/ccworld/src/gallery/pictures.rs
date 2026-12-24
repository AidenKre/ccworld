//! The gallery entry for ships shown as pictures over the cells: the whole screen as a terminal
//! that lays pictures over its cells shows it, with a ship in the beam, one on fire, one locked
//! in ice, one in a block of crystal, and one that sails past them to its berth.
//!
//! Must not know: how a picture reaches a terminal, or where sessions come from.

use ccworld_term::Frame;

use super::compose::{CELL, COLS, FPS, NOW_MS, ROWS, WARM_MS, fleet, session};
use super::raster::composed;
use super::{Entry, RgbFrame};
use crate::model::types::{Activity, BlockReason, CacheClock, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;

/// The frame at which the sailing ship's turn ends and it makes for its berth.
const DONE_FROM: u64 = 5;
/// Frames in all: long enough for the voyage.
const FRAMES: u64 = 40;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "ship-pictures",
        title: "Ships as pictures",
        what_it_shows: "The whole screen at 136 x 40 cells on a terminal that lays pictures over \
            its cells: one ship waits for a permission in the beam, one burns, one lies in the \
            ice of a plan limit, one is encased in crystal, and one finishes its turn and sails \
            past them.",
        check: &[
            "each ship shows its rigging, ports and lanterns, and the flag, the flames and the glint on the ice move while the hull stays sharp",
            "no ship, flag or flame is drawn over a label or over the corners of the selection",
            "where two ships pass, the nearer one lies over the farther one",
            "the beam lights the ship it rests on and passes behind it",
            "the sailing ship leaves no part of itself behind",
        ],
        fps: 5,
        scale: 1,
        frames,
    }]
}

/// The fleet at frame `i`.
fn view(i: u64) -> FleetView {
    let began = NOW_MS - 60_000;
    let sailor = if i < DONE_FROM {
        Activity::Working
    } else {
        Activity::Done { since_ms: NOW_MS }
    };
    let cold = Session {
        cache: Some(CacheClock {
            sent_ms: NOW_MS - 3_600_000,
            lifetime_ms: 3_600_000,
            tokens: 180_000,
        }),
        ..session("cold", "opus", Activity::Anchored { since_ms: began })
    };
    fleet(vec![
        session(
            "asks",
            "opus",
            Activity::Blocked {
                reason: BlockReason::Question,
                since_ms: began,
            },
        ),
        session(
            "burns",
            "sonnet",
            Activity::Error {
                message: "server_error".into(),
                since_ms: began,
            },
        ),
        session(
            "frozen",
            "haiku",
            Activity::Limited {
                resets_at_s: NOW_MS / 1000 + 3_600,
                since_ms: began,
            },
        ),
        cold,
        session("sails", "sonnet", sailor),
    ])
}

/// The frame `composer` makes of the fleet at `t_ms` on the animation clock, `now_ms` on the
/// wall's.
fn compose(composer: &mut Composer, view: &FleetView, now_ms: u64, t_ms: u64) -> Frame {
    let input = ComposeInput {
        view,
        selected: Some("asks"),
        rename: None,
        notices: &[],
        now_ms,
        local: LocalTime::utc(),
        t_ms,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
    };
    composer.compose(&input, COLS, ROWS)
}

/// A composer for a terminal that shows pictures, its fleet sailed to its places.
fn warmed() -> Composer {
    let mut composer = Composer::new();
    composer.set_pictures(true);
    for t_ms in (0..WARM_MS).step_by(200) {
        compose(&mut composer, &view(0), NOW_MS + t_ms - WARM_MS, t_ms);
    }
    composer
}

/// The story as frames.
fn frames() -> Vec<RgbFrame> {
    let mut composer = warmed();
    (0..FRAMES)
        .map(|i| {
            let t = i * 1000 / FPS;
            let frame = compose(&mut composer, &view(i), NOW_MS + t, WARM_MS + t);
            composed(&mut composer, &frame, CELL.0, CELL.1)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_ship_finishes_its_turn_and_the_others_keep_theirs() {
        let states = |i: u64| -> Vec<Activity> {
            view(i).ships.iter().map(|s| s.activity.clone()).collect()
        };
        assert_eq!(states(0)[4], Activity::Working);
        assert_eq!(states(DONE_FROM - 1), states(0));
        assert_eq!(states(DONE_FROM)[4], Activity::Done { since_ms: NOW_MS });
        assert_eq!(states(DONE_FROM)[..4], states(0)[..4]);
    }

    #[test]
    fn the_ships_are_laid_over_the_cells_as_pictures() {
        let mut composer = warmed();
        let frame = compose(&mut composer, &view(0), NOW_MS, WARM_MS);
        let laid = composed(&mut composer, &frame, CELL.0, CELL.1);
        assert_ne!(laid, super::super::raster(&frame, CELL.0, CELL.1));
    }
}
