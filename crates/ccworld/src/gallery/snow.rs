//! The gallery entry of the drifting snow: the whole coarse screen with light snow above the
//! same harbour with heavy snow, 10 frames a second.
//!
//! Must not know: how the frames become a GIF, or how a flake moves.

use super::compose::{CELL, COLS, NOW_MS, ROWS, WARM_MS, fleet, session, warmed};
use super::{Entry, RgbFrame, raster};
use crate::model::types::{Activity, FleetView};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::snowfall::{FRAME_MS, Snow};

/// Frames shown: six seconds, enough for a big gust to cross.
const FRAMES: u64 = 60;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "drifting-snow",
        title: "Drifting snow",
        what_it_shows: "The whole screen at the coarse size, light drifting snow above and heavy \
            drifting snow below, over the same harbour, at ten frames a second for six seconds.",
        check: &[
            "in both, flakes fall one pixel at a time at their own moments; below there are six times as many as above",
            "eddies carry neighbouring flakes together, and a big gust sweeps the snow one way",
            "far flakes are faint and slow, near ones white, two pixels tall and quicker",
            "all but the near flakes fade out where they meet the sea, so the foreground stays clear",
            "ships, labels and the lamp stay readable under the snow",
        ],
        fps: 10,
        scale: 1,
        frames: panels,
    }]
}

/// The two working ships and the anchored one the harbour holds.
fn harbour() -> FleetView {
    let since_ms = NOW_MS - 600_000;
    fleet(vec![
        session("api", "opus", Activity::Working),
        session("web", "haiku", Activity::Working),
        session("docs", "sonnet", Activity::Anchored { since_ms }),
    ])
}

/// A harbour with its ships in place and `snow` falling on it.
fn under(view: &FleetView, snow: Snow) -> Composer {
    let mut composer = warmed(view);
    composer.set_snow(snow);
    composer
}

/// Each frame: light snow, then heavy, one above the other.
fn panels() -> Vec<RgbFrame> {
    let view = harbour();
    let mut both = [Snow::Light, Snow::Heavy].map(|snow| under(&view, snow));
    (0..FRAMES)
        .map(|i| {
            let t = i * FRAME_MS;
            let input = ComposeInput {
                view: &view,
                selected: Some("api"),
                rename: None,
                notices: &[],
                now_ms: NOW_MS + t,
                local: LocalTime::utc(),
                t_ms: WARM_MS + t,
                sea_ice: SeaIce::Auto,
                ice_start: 0,
            };
            let [mut top, below] = both
                .each_mut()
                .map(|c| raster(&c.compose(&input, COLS, ROWS), CELL.0, CELL.1));
            top.height += below.height;
            top.px.extend(below.px);
            top
        })
        .collect()
}
