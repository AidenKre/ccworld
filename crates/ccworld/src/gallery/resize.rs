//! Gallery entry for a window that changes size: the fleet sails in from beyond the edges of
//! a big window, a ship sails to its berth, and the window is made smaller and bigger again
//! with that ship under way.
//!
//! Must not know: how ships sail or snap, only the pictures the composer gives for each size.

use super::everything::{NOW_MS, fleet};
use super::raster::composed;
use super::{Entry, Rgb, RgbFrame};
use crate::model::types::FleetView;
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;

/// The big window in cells; the picture is held in a canvas of this size, so the small window
/// shows as a smaller picture with black round it.
const BIG: (u16, u16) = (204, 60);
/// The small window in cells: the smallest the harbour fills.
const SMALL: (u16, u16) = (136, 40);
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 8);
/// Milliseconds between frames: the main loop's five a second.
const FRAME_MS: u64 = 200;
/// The frame the fleet's last ship starts for its berth, after the others sailed in.
const VOYAGE_AT: u64 = 26;
/// The frame the window shrinks, with that ship half way.
const SHRINK_AT: u64 = 32;
/// The frame the window grows again.
const GROW_AT: u64 = 44;
/// Frames recorded: 11 s.
const FRAMES: u64 = 56;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "resize-snap",
        title: "A window resized with a ship under way",
        what_it_shows: "The full harbour in a 204 x 60 window: the ships sail in from beyond \
            its left and right edges, then one sails to the pier. Half way, the window shrinks \
            to 136 x 40 (the picture is smaller, black round it) and the ship is at the pier at \
            once; later the window grows again. Eleven seconds at five frames a second.",
        check: &[
            "at the start every ship comes in from beyond the picture's edge, none appears in open sea",
            "when the window shrinks, every ship lies at its place in that same frame: none sails",
            "the ship that was under way is at the pier right after the shrink",
            "no ghost or wake is left behind by the resize",
            "when the window grows, the ships stay where they are",
        ],
        fps: 5,
        scale: 1,
        frames,
    }]
}

/// `shot` put on a black canvas of a window of `window` cells, at its top left.
pub(super) fn on_canvas(shot: &RgbFrame, window: (u16, u16)) -> RgbFrame {
    let (w, h) = (window.0 * CELL.0, window.1 * CELL.1);
    let mut px = vec![Rgb::default(); usize::from(w) * usize::from(h)];
    for (y, row) in shot.px.chunks(usize::from(shot.width)).enumerate() {
        let at = y * usize::from(w);
        px[at..at + row.len()].copy_from_slice(row);
    }
    RgbFrame {
        width: w,
        height: h,
        px,
    }
}

/// The size of the window at frame `i`.
fn size_at(i: u64) -> (u16, u16) {
    if (SHRINK_AT..GROW_AT).contains(&i) {
        SMALL
    } else {
        BIG
    }
}

/// The recorded frames: the fleet before the last ship's voyage, then after it.
fn frames() -> Vec<RgbFrame> {
    let (before, after): (FleetView, FleetView) = (fleet(false), fleet(true));
    let mut composer = Composer::new();
    (0..FRAMES)
        .map(|i| {
            let t_ms = i * FRAME_MS;
            let input = ComposeInput {
                view: if i < VOYAGE_AT { &before } else { &after },
                selected: None,
                rename: None,
                notices: &[],
                now_ms: NOW_MS + t_ms,
                local: LocalTime::utc(),
                t_ms,
                sea_ice: SeaIce::Auto,
                ice_start: 0,
            };
            let (cols, rows) = size_at(i);
            let frame = composer.compose(&input, cols, rows);
            let shot = composed(&mut composer, &frame, CELL.0, CELL.1);
            on_canvas(&shot, BIG)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_is_named_resize_snap() {
        let e = entries();
        assert_eq!((e.len(), e[0].name), (1, "resize-snap"));
    }

    #[test]
    fn the_window_is_small_only_between_the_shrink_and_the_growth() {
        assert_eq!(size_at(0), BIG);
        assert_eq!(size_at(SHRINK_AT - 1), BIG);
        assert_eq!(size_at(SHRINK_AT), SMALL);
        assert_eq!(size_at(GROW_AT - 1), SMALL);
        assert_eq!(size_at(GROW_AT), BIG);
    }

    #[test]
    fn every_frame_is_the_big_canvas_and_the_small_window_leaves_black() {
        let all = frames();
        assert_eq!(all.len(), 56);
        let (w, h) = (BIG.0 * CELL.0, BIG.1 * CELL.1);
        assert!(all.iter().all(|f| (f.width, f.height) == (w, h)));
        let black = |f: &RgbFrame, x: u16, y: u16| f.px[usize::from(y * w + x)] == Rgb::default();
        let (x, y) = (SMALL.0 * CELL.0 + 5, 10);
        assert!(!black(&all[0], x, y), "the big window fills the canvas");
        assert!(black(&all[usize::try_from(SHRINK_AT).unwrap_or(0)], x, y));
        assert!(!black(&all[usize::try_from(GROW_AT).unwrap_or(0)], x, y));
    }

    #[test]
    fn the_small_window_frames_come_from_a_snapped_harbour() {
        let all = frames();
        let at = |i: u64| &all[usize::try_from(i).unwrap_or(0)];
        assert_ne!(at(SHRINK_AT - 1), at(SHRINK_AT));
        assert_ne!(at(SHRINK_AT), at(SHRINK_AT + 1), "the sea moves");
    }
}
