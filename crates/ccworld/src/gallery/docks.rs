//! Gallery entry for the two docks: twelve ships stop one at a time, fill the gray dock and
//! the wooden docks in number order, overflow into the anchorage, and take a berth as one frees.
//!
//! Must not know: how the layout chooses a berth; it only sends the fleet to the compositor.

use super::raster::composed;
use super::{Entry, RgbFrame};
use crate::bench::full::full_fleet;
use crate::model::types::{Activity, BlockReason, FleetView};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;

/// Window size in cells: the smallest window the harbour fills.
const SIZE: (u16, u16) = (136, 40);
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 8);
/// The wall clock of the fleet, in milliseconds since the epoch.
const NOW_MS: u64 = 1_700_000_000_000;
/// Milliseconds between frames: the main loop's tick.
const FRAME_MS: u64 = 200;
/// Frames each stage is shown for: six seconds, longer than the longest voyage to a berth.
const HOLD: u64 = 30;
/// Ships that stop, done: one more than the gray dock's six berths.
const DONE: usize = 7;
/// The stage at which each ship stops, two at a time: the seven done ships, then the five
/// blocked ones.
const STOPS: [u64; 12] = [1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6];
/// The ships that go back to work, each with its stage: a done ship at gray berth 3, then a
/// blocked one at wooden berth 2, each freeing a berth for the ship that waits.
const LEAVES: [(usize, u64); 2] = [(2, 7), (8, 8)];
/// Stages: all at sea, six of stopping, two of leaving.
const STAGES: u64 = 9;

/// The activity of ship `i` at stage `stage`.
fn activity(i: usize, stage: u64) -> Activity {
    let stopped = STOPS.get(i).is_some_and(|&at| stage >= at);
    let left = LEAVES.iter().any(|&(ship, at)| ship == i && stage >= at);
    let since_ms = NOW_MS - 60_000;
    if !stopped || left {
        Activity::Working
    } else if i < DONE {
        Activity::Done { since_ms }
    } else {
        Activity::Blocked {
            reason: BlockReason::Question,
            since_ms,
        }
    }
}

/// The fleet at stage `stage`, with no plan limit, so the sea stays clear of ice.
fn fleet(stage: u64) -> FleetView {
    let mut view = full_fleet(NOW_MS, true);
    view.plan_limit = None;
    for (i, ship) in view.ships.iter_mut().enumerate() {
        ship.activity = activity(i, stage);
        ship.subagents = 0;
    }
    view
}

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "dock-berths",
        title: "Ships filling the two docks",
        what_it_shows: "Twelve ships at sea stop two at a time in the smallest window. Seven \
            finish: the first six tie up at the gray dock, island side 1 to 3 from the shore end \
            and then the outer side 4 to 6, and the seventh waits offshore. Five are blocked: \
            four tie up at the wooden docks (west top, east top, west bottom, east bottom) and \
            the fifth waits. Then a done ship and a blocked one go back to work, and the ship \
            waiting for each dock takes the berth that frees.",
        check: &[
            "done ships lie only at the gray dock and blocked ones only at the wooden docks",
            "each dock fills in number order with no gap",
            "a ship waits offshore only while its dock is full",
            "a freed berth is taken by the ship waiting for that dock",
            "every label hangs right under its own ship, in the same place in every frame; one too \
                long for its berth goes on two lines, the name first, which runs on into free \
                cells and is cut with `…` where there are none",
        ],
        fps: 5,
        scale: 1,
        frames,
    }]
}

/// Every stage, each held for `HOLD` frames.
fn frames() -> Vec<RgbFrame> {
    let mut composer = Composer::new();
    (0..STAGES * HOLD)
        .map(|i| {
            let t_ms = i * FRAME_MS;
            let view = fleet(i / HOLD);
            let input = ComposeInput {
                view: &view,
                selected: None,
                rename: None,
                notices: &[],
                now_ms: NOW_MS + t_ms,
                local: LocalTime::utc(),
                t_ms,
                sea_ice: SeaIce::Auto,
                ice_start: 0,
            };
            let frame = composer.compose(&input, SIZE.0, SIZE.1);
            composed(&mut composer, &frame, CELL.0, CELL.1)
        })
        .collect()
}
