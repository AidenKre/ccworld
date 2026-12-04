//! Gallery entry for voyages: one ship, with its label, sails from the fishing grounds to a
//! pier berth, on to the anchorage and back out, on the whole coarse screen.
//!
//! Must not know: how a route is found or how long a voyage takes.

use std::path::PathBuf;

use ccworld_term::{Caps, Frame};

use super::{Entry, RgbFrame, raster};
use crate::model::types::{Activity, BlockReason, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};

/// Window size in cells: the coarse picture.
const COLS: u16 = 136;
/// Window height in cells.
const ROWS: u16 = 40;
/// Pixels per cell, across and down, as in the composed-frame entries.
const CELL: (u16, u16) = (6, 8);
/// The clock the story starts from, in milliseconds.
const NOW_MS: u64 = 1_700_006_400_000;
/// Frames at the fishing grounds before the first voyage.
const LEAD: u64 = 5;
/// Frames each later state lasts: 5.6 s at 5 fps, past the longest voyage of 5 s.
const HOLD: u64 = 28;
/// Frames in the whole story.
const FRAMES: u64 = LEAD + 3 * HOLD;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "ship-voyage",
        title: "Ship voyage",
        what_it_shows: "The whole screen at the coarse size while one session goes Working, \
            Blocked, Done and Working again, so its ship sails from the fishing grounds to a \
            pier berth, on to the anchorage and back to the fishing grounds, label and all.",
        check: &[
            "the ship never crosses land, a pier, a wharf or the breakwater",
            "the new flag, lantern or sails show from the first frame of each voyage",
            "it faces the way it sails, with a wake, and lies in its slot's own facing once there",
            "it moves in small steps and each voyage takes a few seconds",
            "its label goes with it, and it ends in the same fishing slot each time round",
        ],
        fps: 5,
        scale: 1,
        frames,
    }]
}

/// The session's state at frame `i`: fishing, then the pier, the anchorage and fishing again,
/// each state since the first frame of its hold.
fn activity(i: u64) -> Activity {
    let stage = i.saturating_sub(LEAD) / HOLD;
    let since_ms = NOW_MS + (LEAD + stage * HOLD) * 200;
    match stage {
        _ if i < LEAD => Activity::Working,
        0 => Activity::Blocked {
            reason: BlockReason::Question,
            since_ms,
        },
        1 => Activity::Done { since_ms },
        _ => Activity::Working,
    }
}

/// Composes every frame of the story, handing each to `each` with the composer and its input.
fn story(mut each: impl FnMut(&Composer, &ComposeInput, &Frame)) {
    let mut composer = Composer::new();
    let mut ship = Session {
        id: "voyager".to_string(),
        pid: 1,
        cwd: PathBuf::from("work"),
        name: "api".to_string(),
        activity: Activity::Working,
        model: Some("opus".to_string()),
        branch: Some("main".to_string()),
        context: None,
        tokens_per_sec: 40,
        subagents: 0,
        turn_started_ms: None,
        doing: Some("the tests".to_string()),
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
    };
    for i in 0..FRAMES {
        ship.activity = activity(i);
        let view = FleetView {
            ships: vec![ship.clone()],
            total: 1,
            ..FleetView::default()
        };
        let input = ComposeInput {
            view: &view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + i * 200,
            offset_at: &|_| 0,
            t_ms: i * 200,
            sea_ice: SeaIce::Auto,
        };
        let frame = composer.compose(&input, COLS, ROWS, Caps::default());
        each(&composer, &input, &frame);
    }
}

/// The story as gallery frames.
fn frames() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    story(|_, _, f| out.push(raster(f, CELL.0, CELL.1)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_is_registered_as_ship_voyage() {
        let names: Vec<&str> = entries().iter().map(|e| e.name).collect();
        assert_eq!(names, ["ship-voyage"]);
        assert!(
            crate::gallery::registry()
                .iter()
                .any(|e| e.name == "ship-voyage")
        );
    }

    #[test]
    fn the_states_change_after_the_lead_and_each_hold() {
        let began = |n: u64| NOW_MS + (LEAD + n * HOLD) * 200;
        let kind = |i: u64| match activity(i) {
            Activity::Working => "working",
            Activity::Blocked { since_ms, .. } if since_ms == began(0) => "blocked",
            Activity::Done { since_ms } if since_ms == began(1) => "done",
            _ => "other",
        };
        let edges = [
            0,
            LEAD - 1,
            LEAD,
            LEAD + HOLD - 1,
            LEAD + HOLD,
            FRAMES - HOLD - 1,
        ];
        assert_eq!(
            edges.map(kind),
            ["working", "working", "blocked", "blocked", "done", "done"]
        );
        assert_eq!(kind(FRAMES - HOLD), "working");
    }

    #[test]
    fn the_ship_sails_in_small_steps_rests_in_each_slot_and_comes_back_to_where_it_began() {
        let mut spots = Vec::new();
        let mut times = Vec::new();
        story(|c, input, f| {
            assert_eq!(input.view.total, 1);
            assert_eq!(input.t_ms, input.now_ms - NOW_MS);
            assert_eq!(input.t_ms % 200, 0);
            times.push(input.t_ms);
            assert_eq!((f.cols(), f.rows()), (COLS, ROWS));
            spots.push((c.positions()[0].1, c.positions()[0].2));
        });
        assert_eq!(spots.len(), usize::try_from(FRAMES).unwrap_or(0));
        let want: Vec<u64> = (0..FRAMES).map(|i| i * 200).collect();
        assert_eq!(times, want, "one frame every 200 ms from 0");
        assert_eq!(spots.first(), spots.last(), "back in the same slot");
        let at = |i: u64| spots[usize::try_from(i).unwrap_or(0)];
        let mut rests = vec![at(0)];
        for end in [LEAD + HOLD, LEAD + 2 * HOLD, FRAMES] {
            // Resting in its slot for the last frames of each state.
            assert_eq!(at(end - 1), at(end - 3), "rests by frame {end}");
            rests.push(at(end - 1));
        }
        rests.dedup();
        assert_eq!(rests.len(), 4, "three slots and back: {rests:?}");
        for w in spots.windows(2) {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            assert!(dx.abs() <= 8 && dy.abs() <= 8, "a step of {dx}, {dy}");
        }
        let moving = spots.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(moving >= 30, "{moving} frames under way");
    }
}
