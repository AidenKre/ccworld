//! The water a dory may use: which pixels of the picture the land and its snow, the things
//! standing on it, the skerries' rocks and the harbour works cover, read once per view from the
//! very painting the scene shows, and whether a dory placed at a point, with room round it,
//! touches any of them. Drifting ice lies flat on the water and is not in the way.
//!
//! Must not know: ships, a dory's trip, time.

use std::sync::{Arc, Mutex, PoisonError};

use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::geo::{LandMask, View};
use super::super::scene::paint_solid_statics;
use super::dory_box;

/// How many views' water is kept at once.
const KEPT_VIEWS: usize = 4;

/// The covered pixels of one view, as sums over rectangles so a box is asked in four reads.
#[derive(Debug)]
pub(super) struct Water {
    /// Picture width.
    w: i32,
    /// Picture height.
    h: i32,
    /// At `y * (w + 1) + x`, how many covered pixels lie left of column `x` and above row `y`.
    sums: Vec<u32>,
}

impl Water {
    /// The water of `view`, built on first use. The last few views are kept: a window being
    /// resized passes through many sizes, and a scene draws one at a time.
    pub(super) fn of(view: &View) -> Arc<Water> {
        static VIEWS: Mutex<Vec<(View, Arc<Water>)>> = Mutex::new(Vec::new());
        let found = VIEWS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(v, _)| v == view)
            .map(|(_, w)| Arc::clone(w));
        if let Some(w) = found {
            return w;
        }
        let made = Arc::new(Water::painted(view));
        let mut views = VIEWS.lock().unwrap_or_else(PoisonError::into_inner);
        if views.len() >= KEPT_VIEWS {
            views.remove(0);
        }
        views.push((*view, Arc::clone(&made)));
        made
    }

    /// The water of `view` from [`picture_cover`].
    fn painted(view: &View) -> Water {
        Water::from_cover(view.w, view.h, &picture_cover(view))
    }

    /// The water of a `w` by `h` picture whose covered pixels are true in `cover`, row by row.
    pub(super) fn from_cover(w: i32, h: i32, cover: &[bool]) -> Water {
        let wide = usize::try_from(w + 1).unwrap_or(0);
        let rows = usize::try_from(h).unwrap_or(0);
        let mut sums = vec![0u32; wide * (rows + 1)];
        for y in 0..rows {
            let mut run = 0;
            for x in 0..wide - 1 {
                run += u32::from(cover.get(y * (wide - 1) + x).copied().unwrap_or(false));
                sums[(y + 1) * wide + x + 1] = sums[y * wide + x + 1] + run;
            }
        }
        Water { w, h, sums }
    }

    /// Whether any pixel of the inclusive box (left, top, right, bottom) is covered. Pixels
    /// off the picture are not.
    pub(super) fn covered(&self, (x0, y0, x1, y1): (i32, i32, i32, i32)) -> bool {
        let (x0, y0, x1, y1) = (x0.max(0), y0.max(0), x1.min(self.w - 1), y1.min(self.h - 1));
        if x0 > x1 || y0 > y1 {
            return false;
        }
        let at = |x: i32, y: i32| {
            usize::try_from(y * (self.w + 1) + x)
                .ok()
                .and_then(|i| self.sums.get(i).copied())
                .unwrap_or(0)
        };
        at(x1 + 1, y1 + 1) + at(x0, y0) > at(x0, y1 + 1) + at(x1 + 1, y0)
    }
}

/// Whether the static picture covers each pixel of `view` with something standing out of the
/// water, row by row: every pixel the land, the skerries' rocks, the harbour works and the
/// things paint differently on two grounds of different colour, as a layer that blends over
/// the sea changes at least one of them. The drifting ice lies flat on the water and is left
/// out.
pub(super) fn picture_cover(view: &View) -> Vec<bool> {
    let mask = LandMask::new(view);
    let ground = |col: Rgb| {
        let mut c = Canvas::new(view.w, view.h);
        for y in 0..view.h {
            c.hline(0, view.w - 1, y, col, 256);
        }
        let blank = c.pixels().to_vec();
        paint_solid_statics(&mut c, view, &mask);
        let changed: Vec<bool> = c.pixels().iter().zip(blank).map(|(p, b)| *p != b).collect();
        changed
    };
    let (a, b) = (ground(Rgb::new(0, 0, 0)), ground(Rgb::new(77, 133, 201)));
    a.iter().zip(b).map(|(a, b)| *a || b).collect()
}

/// Whether a dory at `at` (as `paint_dory` places it) with `room` pixels round its box across
/// and down is on open water: its plank on a sea row however far it moves within the room, and
/// nothing of the picture under it.
pub(super) fn clear(view: &View, at: (i32, i32), room: (i32, i32)) -> bool {
    let (x0, y0, x1, y1) = dory_box(view, at);
    view.on_sea_row(at.1 - room.1)
        && view.on_sea_row(at.1 + room.1)
        && !Water::of(view).covered((x0 - room.0, y0 - room.1, x1 + room.0, y1 + room.1))
}
