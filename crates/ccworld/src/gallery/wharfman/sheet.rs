//! The sheet of the men who meet the ships: his walk each way, what he does while he waits and
//! at the fire, and the fire, moving side by side on the dark sea, on snow and on the night sky.
//!
//! Must not know: when a man does any of this in the program.

use std::sync::Arc;

use ccworld_term::{Rgb, Sprite};

use super::super::RgbFrame;
use super::super::raster::overlay;
use crate::world::wharfman::{Facing, Look, Pose, portrait};

/// The dark sea, snow, and the night sky.
const GROUNDS: [Rgb; 3] = [
    Rgb::new(14, 34, 62),
    Rgb::new(232, 238, 248),
    Rgb::new(6, 10, 28),
];
/// One place of the sheet, in picture pixels.
const PLACE: (u16, u16) = (15, 14);
/// Where the feet stand in a place.
const FEET: (i32, i32) = (7, 11);
/// Places across.
const ACROSS: u16 = 5;
/// Frames of the sheet: one round of the walk.
const FRAMES: usize = 8;

/// What each place of a ground shows at `tick`, row by row.
fn looks(tick: usize) -> [Look; 10] {
    use Facing::{Away, Left, Right, Toward};
    let walk = |facing| Look::Man(facing, Pose::Walk(tick));
    // A movement in the middle of the round, between two of standing still.
    let then = |first, during| {
        if (2..6).contains(&tick) {
            during
        } else {
            first
        }
    };
    let both = |a, b| if tick.is_multiple_of(2) { a } else { b };
    [
        walk(Right),
        walk(Left),
        walk(Toward),
        walk(Away),
        Look::Man(Right, then(Pose::Stand, Pose::Glance)),
        Look::Man(Right, then(Pose::Stand, Pose::Lift)),
        Look::Man(Right, both(Pose::Stand, Pose::Stamp(tick % 4 == 1))),
        Look::Man(Right, then(Pose::Warm, both(Pose::Rub, Pose::Warm))),
        Look::Fire(tick),
        Look::Man(Left, both(Pose::Warm, Pose::WarmStamp)),
    ]
}

/// The frames of the sheet: one ground beside the other.
pub(super) fn frames() -> Vec<RgbFrame> {
    (0..FRAMES).map(frame).collect()
}

/// The sheet at `tick`.
fn frame(tick: usize) -> RgbFrame {
    let (wide, high) = (PLACE.0 * ACROSS * 3, PLACE.1 * 2);
    let ground = |i: usize| GROUNDS[i % usize::from(wide) / usize::from(PLACE.0 * ACROSS)];
    let mut out = RgbFrame {
        width: wide,
        height: high,
        px: (0..usize::from(wide) * usize::from(high))
            .map(ground)
            .collect(),
    };
    for (n, look) in (0_u16..).zip(looks(tick).into_iter().cycle().take(30)) {
        let Some((picture, from)) = portrait(look, &|_, _| false) else {
            continue;
        };
        let (ground, place) = (n / 10, n % 10);
        let column = ground * ACROSS + place % ACROSS;
        let sprite = Sprite {
            key: (0, 0),
            picture: Arc::new(picture),
            x: i32::from(column * PLACE.0) + FEET.0 + from.0,
            y: i32::from(place / ACROSS * PLACE.1) + FEET.1 + from.1,
            z: 0,
            clip: None,
        };
        // Cells of 2 x 4 pixels: one device pixel to a picture pixel.
        overlay(&mut out, &sprite, (2, 4));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_of_every_ground_shows_somebody_who_moves() {
        let frames = frames();
        assert_eq!(frames.len(), 8);
        assert_eq!((frames[0].width, frames[0].height), (225, 28));
        for (row, column) in (0..2_usize).flat_map(|r| (0..15_usize).map(move |c| (r, c))) {
            let place = |f: &RgbFrame| -> Vec<Rgb> {
                (0..14 * 15)
                    .map(|i| f.px[(row * 14 + i / 15) * 225 + column * 15 + i % 15])
                    .collect()
            };
            let first = place(&frames[0]);
            assert_eq!(first[0], GROUNDS[column / 5], "{row} {column}: its corner");
            let painted = first.iter().filter(|&&p| p != GROUNDS[column / 5]).count();
            assert!(painted > 40, "{row} {column}: {painted}");
            assert!(
                frames.iter().any(|f| place(f) != first),
                "{row} {column} keeps still"
            );
        }
    }
}
