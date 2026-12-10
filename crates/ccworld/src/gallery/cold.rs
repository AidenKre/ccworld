//! Gallery entries for ships whose prompt cache goes cold: the whole screen as a time-lapse of
//! the last ten minutes of their caches, and the same story cropped and enlarged on one ship.
//!
//! Must not know: how the cache's life is read from a transcript.

use super::compose::{CELL, NOW_MS, WARM_MS, fleet, session, warmed};
use super::{Entry, RgbFrame, raster};
use crate::model::types::{
    Activity, BlockReason, CacheClock, FleetView, Session, Usage, UsageWindow,
};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};

/// Wall-clock milliseconds each frame of the time-lapse stands for: ten seconds, so twelve
/// minutes pass in 72 frames, 14.4 s at five a second.
const LAPSE_MS: u64 = 10_000;
/// Frames of the time-lapse: twelve minutes.
const LAPSE: u64 = 72;
/// Frames held at the end with every cold ship frozen, at the real five a second.
const HOLD: u64 = 15;
/// A cache's life in the story: one hour.
const HOUR: u64 = 3_600_000;
/// The crop of the close-up, in raster pixels of the coarse screen: left, top, width, height.
/// It frames the middle and the next slot west of the anchorage's north row.
const CLOSE: (u32, u32, u32, u32) = (296, 28, 170, 88);
/// Warm anchored ships listed before the story's own in the close-up: the anchorage keeps its
/// first four ships far apart, so with these four ahead of them the selected ship and its
/// errored neighbour take the fifth and seventh slots, side by side in the north row.
const AHEAD: [&str; 4] = ["north", "south", "west", "east"];

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "cold-freeze",
            title: "Cold freeze",
            what_it_shows: "The whole screen at the coarse size over twelve minutes, sped up: \
                five ships whose prompt caches expire one after another freeze into blocks of \
                ice crystal over the last ten minutes of each cache, from the waterline up; two \
                stay warm, one of them a small conversation that never freezes. Then it holds \
                at real speed with the cold ships frozen and glinting.",
            check: &[
                "a cold ship reads as encased in a faceted cyan crystal, with a point over each mast, not as snow, floe or the plan-limit frost",
                "the freeze builds slowly from the waterline up, and only the ships whose time is near",
                "the ship stays visible inside the ice: rig, hull and lit ports show through",
                "the blocked, the errored and the done ship still read as such: flag, fire, spotlight and lantern on top",
                "the thin orange brackets stand outside the whole block of ice of the selected ship, from the first of it, centred on its hull, and never cut through a point; labels are where they were, none hidden by ice",
                "the warm ships, and the small conversation, never freeze and keep bobbing; an iced ship holds still",
            ],
            fps: 5,
            scale: 1,
            frames: harbour,
        },
        Entry {
            name: "cold-freeze-close",
            title: "Cold freeze close up",
            what_it_shows: "The same twelve minutes cropped and enlarged on the selected ship and \
                its errored neighbour, on sea iced over by a nearly spent plan.",
            check: &[
                "the faces of each point are lit on the left and shaded on the right",
                "the front of the ice rises evenly and the points come last",
                "a glint now and then once set, never a flicker",
                "the block's outline shows on the pale sea ice as well as on open water",
                "the fire of the errored ship burns on top of its ice",
            ],
            fps: 5,
            scale: 3,
            frames: close,
        },
    ]
}

/// A session whose cache, of `tokens`, expires `expires_ms` after the story starts.
fn chilled(mut s: Session, expires_ms: u64, tokens: u64) -> Session {
    s.cache = Some(CacheClock {
        sent_ms: NOW_MS + expires_ms - HOUR,
        lifetime_ms: HOUR,
        tokens,
    });
    s
}

/// The fleet of the story.
fn view() -> FleetView {
    let min = 60_000;
    let since_ms = NOW_MS - 600_000;
    fleet(vec![
        chilled(
            session("api", "opus", Activity::Done { since_ms }),
            8 * min,
            158_000,
        ),
        session("web", "haiku", Activity::Working),
        chilled(
            session("docs", "sonnet", Activity::Anchored { since_ms }),
            4 * min,
            92_000,
        ),
        chilled(
            session(
                "cli",
                "opus",
                Activity::Blocked {
                    reason: BlockReason::Permission {
                        tool: "Bash".to_string(),
                    },
                    since_ms,
                },
            ),
            10 * min,
            210_000,
        ),
        chilled(
            session(
                "ops",
                "sonnet",
                Activity::Error {
                    message: "overloaded".to_string(),
                    since_ms,
                },
            ),
            11 * min,
            120_000,
        ),
        chilled(session("db", "haiku", Activity::Working), 6 * min, 30_000),
        chilled(
            session("ui", "opus", Activity::Anchored { since_ms }),
            12 * min,
            64_000,
        ),
    ])
}

/// The composed screen at frame `i`: the wall clock sped up, the animation clock not.
fn frame(composer: &mut Composer, view: &FleetView, i: u64) -> RgbFrame {
    let wall = i.min(LAPSE) * LAPSE_MS + i.saturating_sub(LAPSE) * 200;
    let input = ComposeInput {
        view,
        selected: Some("api"),
        rename: None,
        notices: &[],
        now_ms: NOW_MS + wall,
        offset_at: &|_| 0,
        t_ms: WARM_MS + i * 200,
        sea_ice: SeaIce::Auto,
    };
    let f = composer.compose(&input, super::compose::COLS, super::compose::ROWS);
    raster(&f, CELL.0, CELL.1)
}

/// The whole story at the coarse size, over `view`.
fn story(view: &FleetView) -> Vec<RgbFrame> {
    let mut composer = warmed(view);
    (0..LAPSE + HOLD)
        .map(|i| frame(&mut composer, view, i))
        .collect()
}

/// The story on open water.
fn harbour() -> Vec<RgbFrame> {
    story(&view())
}

/// The story with the sea iced over by a nearly spent plan and `AHEAD` anchored first, cropped
/// to `CLOSE`.
fn close() -> Vec<RgbFrame> {
    let (x0, y0, w, h) = CLOSE;
    let mut view = view();
    let since_ms = NOW_MS - 600_000;
    let ahead = AHEAD.map(|id| session(id, "haiku", Activity::Anchored { since_ms }));
    view.ships.splice(0..0, ahead);
    view.total = view.ships.len();
    view.usage = Some(Usage {
        five_hour: Some(UsageWindow {
            used_pct: 97,
            resets_at_s: NOW_MS / 1000 + 3_600,
        }),
        seven_day: None,
    });
    story(&view)
        .into_iter()
        .map(|f| {
            let mut px = Vec::new();
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    let at = usize::try_from(y * u32::from(f.width) + x).unwrap_or(0);
                    px.push(f.px.get(at).copied().unwrap_or_default());
                }
            }
            RgbFrame {
                width: u16::try_from(w).unwrap_or(0),
                height: u16::try_from(h).unwrap_or(0),
                px,
            }
        })
        .collect()
}
