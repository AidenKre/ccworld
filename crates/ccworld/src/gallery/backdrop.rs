//! Gallery entries for the night sky, the sea with its swell and aurora, and the skerries and
//! drifting ice.
//!
//! Must not know: how the backdrop is painted, only that it paints a `Canvas` for a view and a
//! time.

use super::{Entry, Rgb, RgbFrame};
use crate::world::backdrop::{paint_skerries, paint_sky_and_sea};
use crate::world::canvas::Canvas;
use crate::world::fixed::fx;
use crate::world::geo::{LandMask, View};
use crate::world::scene::SEA_STEP_S;

/// Frames of the aurora entry, one per sea step: 200 seconds.
const AURORA_FRAMES: i32 = 50;
/// Frames of the skerries entry, one per sea step: 48 seconds.
const ICE_FRAMES: i32 = 12;

/// The backdrop's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "sea-aurora",
            title: "Sea and aurora",
            what_it_shows: "The night sky, the aurora and the sea at both pixel sizes (coarse \
                on the left, fine on the right), over 200 seconds at one frame per 4 second \
                sea step, the steps the main loop shows. The swell drifts east k pixels every \
                3 seconds throughout.",
            check: &[
                "the aurora is a green and violet glow low in the sky, under the top bar, \
                    with soft curtains that sway and brighten in turn, a little at each step",
                "the stars and the crescent moon stay put and are never washed out by it",
                "faint green glints on the sea below it follow the curtains",
                "the swell streaks drift east, all together, and never leap",
                "the two sizes show the same scene, the right one with finer pixels",
            ],
            fps: 8,
            scale: 1,
            frames: sea_aurora,
        },
        Entry {
            name: "drift-ice",
            title: "Skerries and drift ice",
            what_it_shows: "Rocky skerries capped with snow and small floes of ice on open \
                sea, at both pixel sizes, over twelve 4 second sea steps of swell. The skerries \
                and ice stay where they are while the swell moves past them.",
            check: &[
                "skerries are dark rocks with a snow cap and a pale waterline",
                "floes are thin pale slabs with a lighter top and a shadow below",
                "none sits on land, on the horizon or at the bottom edge of the sea",
                "the skerries and floes do not jump when the swell moves",
            ],
            fps: 2,
            scale: 1,
            frames: drift_ice,
        },
    ]
}

/// The canvas of `view` at second `s`, with the skerries and ice when there is a `mask`.
fn paint(view: &View, mask: Option<&LandMask>, s: i32) -> Canvas {
    let mut c = Canvas::new(view.w, view.h);
    paint_sky_and_sea(&mut c, view, fx(s));
    if let Some(mask) = mask {
        paint_skerries(&mut c, view, mask);
    }
    c
}

/// A coarse canvas blown up to the fine size next to a fine one, as one frame.
fn side_by_side(coarse: &Canvas, fine: &Canvas) -> RgbFrame {
    let (w, h) = (fine.width(), fine.height());
    let mut px: Vec<Rgb> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.push(coarse.get(x / 2, y / 2).unwrap_or_default());
        }
        for x in 0..w {
            px.push(fine.get(x, y).unwrap_or_default());
        }
    }
    RgbFrame {
        width: u16::try_from(2 * w).unwrap_or(0),
        height: u16::try_from(h).unwrap_or(0),
        px,
    }
}

/// Frames of both sizes at each of `seconds`, drawing the rocks when `rocks`.
fn frames(seconds: impl Iterator<Item = i32>, rocks: bool) -> Vec<RgbFrame> {
    let (coarse, fine) = (View::new(1), View::new(2));
    let masks = (LandMask::new(&coarse), LandMask::new(&fine));
    seconds
        .map(|s| {
            let a = paint(&coarse, rocks.then_some(&masks.0), s);
            let b = paint(&fine, rocks.then_some(&masks.1), s);
            side_by_side(&a, &b)
        })
        .collect()
}

/// The second of sea step `i`.
fn step_s(i: i32) -> i32 {
    i * i32::try_from(SEA_STEP_S).unwrap_or(0)
}

/// The aurora over consecutive sea steps.
fn sea_aurora() -> Vec<RgbFrame> {
    frames((0..AURORA_FRAMES).map(step_s), false)
}

/// The swell past the skerries and ice over consecutive sea steps.
fn drift_ice() -> Vec<RgbFrame> {
    frames((0..ICE_FRAMES).map(step_s), true)
}

#[cfg(test)]
mod tests {
    use super::{drift_ice, frames, sea_aurora};

    #[test]
    fn the_sea_entries_show_one_frame_per_four_second_sea_step() {
        let aurora = sea_aurora();
        assert_eq!(aurora.len(), 50);
        assert_eq!(aurora[3], frames([12].into_iter(), false)[0]);
        assert_ne!(aurora[3], aurora[4]);
        let ice = drift_ice();
        assert_eq!(ice.len(), 12);
        assert_eq!(ice[2], frames([8].into_iter(), true)[0]);
    }
}
