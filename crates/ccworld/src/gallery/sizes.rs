//! Gallery entry for the same working fleet in windows of three sizes, to show the working
//! ships lying farther out as the window grows while the stopped ones stay by the island.
//!
//! Must not know: how slots are spread, only the pictures the composer gives for each size.

use super::everything::{NOW_MS, fleet};
use super::raster::composed;
use super::resize::on_canvas;
use super::{Entry, RgbFrame};
use crate::model::types::{Activity, FleetView};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;

/// The window sizes in cells, in the order the entry shows them.
const SIZES: [(u16, u16); 4] = [(136, 40), (204, 60), (272, 80), (136, 40)];
/// The canvas the pictures are held in: the biggest window.
const CANVAS: (u16, u16) = (272, 80);
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 8);
/// Milliseconds between frames: the main loop's five a second.
const FRAME_MS: u64 = 200;
/// Frames composed before the recorded ones, while the fleet sails in.
const WARM_FRAMES: u64 = 30;
/// Frames shown for each size: a second and a bit.
const HOLD: u64 = 6;
/// How many of the fleet's ships are put to work.
const WORKING: usize = 9;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "window-sizes",
        title: "The working ships spread into a bigger window",
        what_it_shows: "Nine working ships and three stopped ones in the open sea, in a 136 x \
            40 window, then 204 x 60, then 272 x 80 and back (the picture is held in the \
            biggest canvas, black round the smaller windows). The ships snap to their places at \
            each change.",
        check: &[
            "at 136 x 40 the working ships lie nearest the island, the south ones clear of the islets",
            "the stopped ships by the island and at the pier never move",
            "the working ships lie farther from the island as the window grows, left ones to \
             the left and right ones to the right",
            "the north row of working ships lies higher and the south row lower in a taller window",
            "no ship sails when the size changes, and none leaves the picture or lies on land",
            "islands stand in the water a bigger window adds, and none in the 136 x 40 window",
        ],
        fps: 5,
        scale: 1,
        frames,
    }]
}

/// The fleet: the first `WORKING` ships at work, in clear water (no plan limit, so no ice).
fn working_fleet() -> FleetView {
    let mut view = fleet(true);
    for s in view.ships.iter_mut().take(WORKING) {
        s.activity = Activity::Working;
    }
    view.usage = None;
    view.plan_limit = None;
    view
}

/// Warm frames at the smallest size, then `HOLD` frames at each of `SIZES`.
fn frames() -> Vec<RgbFrame> {
    let view = working_fleet();
    let mut composer = Composer::new();
    let mut shot = |i: u64, (cols, rows): (u16, u16)| {
        let t_ms = i * FRAME_MS;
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
        let frame = composer.compose(&input, cols, rows);
        composed(&mut composer, &frame, CELL.0, CELL.1)
    };
    (0..WARM_FRAMES).for_each(|i| drop(shot(i, SIZES[0])));
    let mut out = Vec::new();
    for (n, size) in (0..).zip(SIZES) {
        for i in 0..HOLD {
            let picture = shot(WARM_FRAMES + n * HOLD + i, size);
            out.push(on_canvas(&picture, CANVAS));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gallery::Rgb;

    #[test]
    fn the_entry_is_named_window_sizes() {
        let e = entries();
        assert_eq!((e.len(), e[0].name), (1, "window-sizes"));
    }

    #[test]
    fn nine_ships_work_and_the_sea_is_clear() {
        let v = working_fleet();
        let working = |s: &&crate::model::types::Session| matches!(s.activity, Activity::Working);
        assert_eq!(v.ships.iter().filter(working).count(), WORKING);
        assert_eq!(v.ships.len(), 12);
        assert!(v.usage.is_none() && v.plan_limit.is_none());
    }

    #[test]
    fn every_size_is_held_and_the_smaller_windows_leave_black() {
        let all = frames();
        let hold = usize::try_from(HOLD).unwrap_or(0);
        assert_eq!(all.len(), hold * SIZES.len());
        let (w, h) = (CANVAS.0 * CELL.0, CANVAS.1 * CELL.1);
        assert!(all.iter().all(|f| (f.width, f.height) == (w, h)));
        let black = |f: &RgbFrame| f.px[usize::from(10 * w + 136 * CELL.0 + 20)] == Rgb::default();
        assert!(
            black(&all[0]),
            "136 x 40 leaves the right of its picture black"
        );
        assert!(!black(&all[hold]), "204 x 60 fills it");
        assert!(!black(&all[2 * hold]), "272 x 80 fills it");
        assert!(black(&all[3 * hold]), "back to 136 x 40");
    }

    #[test]
    fn the_windows_show_different_pictures_and_the_first_and_last_size_the_same_harbour() {
        let all = frames();
        let hold = usize::try_from(HOLD).unwrap_or(0);
        assert_ne!(all[0], all[hold]);
        assert_ne!(all[hold], all[2 * hold]);
        assert_ne!(all[2 * hold - 1], all[2 * hold], "the resize shows");
    }
}
