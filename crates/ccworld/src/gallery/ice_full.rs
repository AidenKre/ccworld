//! Gallery entries for the sea ice freezing the whole sea: the 5-hour usage climbing from 70%
//! to 100% with the ice starting at the default 75%, in the smallest window and in a big one,
//! with ships working, idle at anchor and waiting at the pier.
//!
//! Must not know: how the ice is shaped or painted, only the screens the composer gives.

use crate::ui::text::LocalTime;
use std::path::PathBuf;

use super::{Entry, RgbFrame, raster};
use crate::model::types::{Activity, BlockReason, FleetView, Session, Usage, UsageWindow};
use crate::prefs::{ICE_START_DEFAULT, SeaIce};
use crate::ui::compose::{ComposeInput, Composer};

/// Frames per second: the main loop's rate.
const FPS: u16 = 5;
/// Milliseconds between frames.
const FRAME_MS: u64 = 1000 / FPS as u64;
/// The clock the story starts from, in milliseconds.
const NOW_MS: u64 = 1_700_006_400_000;
/// Frames composed before the recorded ones, while the fleet sails in.
const WARM_FRAMES: u64 = 30;
/// The usage the climb starts from and ends at, in percent of the 5-hour limit.
const CLIMB: (u64, u64) = (70, 100);
/// Frames of the climb: fifteen seconds.
const CLIMB_FRAMES: u64 = 75;
/// Frames the full ice is held at the end: two seconds.
const HOLD_FRAMES: u64 = 10;
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 8);

/// The ships, as (name, activity): three working, two idle at anchor, one done and two
/// waiting at the pier.
fn ships() -> Vec<(&'static str, Activity)> {
    let since_ms = NOW_MS - 120_000;
    let blocked = |reason| Activity::Blocked { reason, since_ms };
    vec![
        ("api", Activity::Working),
        ("web", Activity::Working),
        ("docs", Activity::Working),
        ("infra", Activity::Anchored { since_ms }),
        ("notes", Activity::Anchored { since_ms }),
        ("site", Activity::Done { since_ms }),
        ("cli", blocked(BlockReason::Question)),
        ("data", blocked(BlockReason::Plan)),
    ]
}

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "ice-climbs-to-full",
            title: "Ice climbs to full",
            what_it_shows: "The whole 136 x 40 screen with the 5-hour usage climbing from 70% to \
                100% over fifteen seconds and held there for two, the ice starting at the \
                default 75%. Three ships work, two lie idle at anchor, one is done and two wait \
                at the pier.",
            check: &[
                "no ice until 75%, then it closes in from the corners and edges of the sea",
                "the open water is one rounded pool round the island, never with straight sides",
                "the pool shrinks at every step and its edge holds still between steps",
                "at 100% the whole sea is frozen, right up to the island, the pier and the anchorage",
                "no ice on land or in the sky",
                "every ship, label and the lighthouse stay readable on the ice",
            ],
            fps: FPS,
            scale: 1,
            frames: climb,
        },
        Entry {
            name: "ice-full-272x80",
            title: "Full ice in a big window",
            what_it_shows: "The same fleet in a 272 x 80 window with the 5-hour usage at 100%: \
                the whole sea frozen. Two seconds.",
            check: &[
                "every sea pixel is ice, out to the edges of the window and up to the island",
                "no ice on land or in the sky",
                "every ship and label stays readable on the ice",
            ],
            fps: FPS,
            scale: 1,
            frames: full_wide,
        },
    ]
}

/// The usage shown in recorded frame `i`: the climb in straight steps, then held at the top.
fn pct_at(i: u64) -> u32 {
    let (from, to) = CLIMB;
    let pct = from + (to - from) * i.min(CLIMB_FRAMES) / CLIMB_FRAMES;
    u32::try_from(pct).unwrap_or(100)
}

/// The fleet with the 5-hour window at `pct` percent used.
pub(super) fn fleet(pct: u32) -> FleetView {
    let sessions: Vec<Session> = ships()
        .into_iter()
        .map(|(id, activity)| Session {
            id: id.to_string(),
            pid: 1,
            cwd: PathBuf::from("work"),
            name: id.to_string(),
            tokens_per_min: if activity == Activity::Working {
                2_400
            } else {
                0
            },
            activity,
            model: Some("opus".to_string()),
            branch: Some("main".to_string()),
            context: None,
            subagents: 0,
            turn_started_ms: None,
            doing: Some("the tests".to_string()),
            usage_share_pct: None,
            hooks_seen: true,
            compaction: None,
            cache: None,
            sign_ms: None,
        })
        .collect();
    FleetView {
        total: sessions.len(),
        ships: sessions,
        usage: Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct: pct,
                resets_at_s: NOW_MS / 1000 + 3600,
            }),
            seven_day: None,
        }),
        ..FleetView::default()
    }
}

/// The screens of a `cols` x `rows` window for `frames` recorded frames, with the usage of
/// recorded frame `i` given by `pct`; the warm frames use the first frame's usage.
fn story(cols: u16, rows: u16, frames: u64, pct: impl Fn(u64) -> u32) -> Vec<RgbFrame> {
    let mut composer = Composer::new();
    let mut out = Vec::new();
    for i in 0..WARM_FRAMES + frames {
        let view = fleet(pct(i.saturating_sub(WARM_FRAMES)));
        let t_ms = i * FRAME_MS;
        let input = ComposeInput {
            view: &view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::FiveHour,
            ice_start: ICE_START_DEFAULT,
        };
        let frame = composer.compose(&input, cols, rows);
        if i >= WARM_FRAMES {
            out.push(raster(&frame, CELL.0, CELL.1));
        }
    }
    out
}

/// The climb and the hold in the smallest window.
fn climb() -> Vec<RgbFrame> {
    story(136, 40, CLIMB_FRAMES + HOLD_FRAMES, pct_at)
}

/// Two seconds of full ice in a 272 x 80 window.
fn full_wide() -> Vec<RgbFrame> {
    story(272, 80, HOLD_FRAMES, |_| 100)
}

#[cfg(test)]
mod tests {
    use super::{CLIMB_FRAMES, HOLD_FRAMES, climb, fleet, full_wide, pct_at, ships};
    use crate::model::types::{Activity, Zone};

    #[test]
    fn the_usage_climbs_from_70_to_100_in_fifteen_seconds_and_holds() {
        assert_eq!(pct_at(0), 70);
        assert_eq!(pct_at(25), 80, "a percent every two and a half frames");
        assert_eq!(pct_at(CLIMB_FRAMES), 100);
        assert_eq!(pct_at(CLIMB_FRAMES + HOLD_FRAMES), 100);
        assert!((1..=CLIMB_FRAMES).all(|i| pct_at(i) >= pct_at(i - 1)));
        let view = fleet(83);
        let five = view.usage.and_then(|u| u.five_hour).map(|w| w.used_pct);
        assert_eq!(five, Some(83));
    }

    #[test]
    fn the_fleet_works_rests_and_waits_at_the_pier() {
        let zones: Vec<Option<Zone>> = ships().iter().map(|(_, a)| a.zone()).collect();
        let count = |z| zones.iter().filter(|&&x| x == Some(z)).count();
        assert_eq!(
            (
                count(Zone::Fishing),
                count(Zone::Anchorage),
                count(Zone::Pier)
            ),
            (3, 3, 2)
        );
        let idle = ships()
            .iter()
            .filter(|(_, a)| matches!(a, Activity::Anchored { .. }))
            .count();
        assert_eq!(idle, 2);
    }

    #[test]
    fn the_frames_are_the_whole_screen_of_each_window() {
        let frames = climb();
        let n = usize::try_from(CLIMB_FRAMES + HOLD_FRAMES).unwrap_or(0);
        assert_eq!(frames.len(), n);
        assert_eq!((frames[0].width, frames[0].height), (136 * 6, 40 * 8));
        let wide = full_wide();
        assert_eq!(wide.len(), usize::try_from(HOLD_FRAMES).unwrap_or(0));
        assert_eq!((wide[0].width, wide[0].height), (272 * 6, 80 * 8));
    }
}
