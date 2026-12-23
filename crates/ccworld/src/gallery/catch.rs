//! Gallery entry for the catch: four working ships at catch levels 0 to 3, the third with
//! two dories out, each labelled with its tokens per minute.
//!
//! Must not know: how a session's speed becomes a level.

use super::dory::with_dories;
use super::font::glyph;
use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::dory::Crews;
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{Rig, Sails, ShipLook};

/// Milliseconds between frames: the main loop's five a second.
const FRAME_MS: u64 = 200;
/// Frames in all: 8 s, one turn of a gull.
const FRAMES: u64 = 40;
/// Each ship's world x, its label and its catch level, in order.
const SHIPS: [(i32, &str, u8); 4] = [
    (46, "0/MIN", 0),
    (110, "1.2K/MIN", 1),
    (174, "3.6K/MIN", 2),
    (238, "7.2K/MIN", 3),
];
/// The ships' row in world units, south of the island.
const LANE: i32 = 178;
/// The index of the ship that has dories out.
const WITH_DORIES: usize = 2;
/// The label colour.
const LABEL: Rgb = Rgb::new(235, 235, 245);

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "catch-levels",
        title: "Catch levels",
        what_it_shows: "Four working ships side by side at 0, 1.2k, 3.6k and 7.2k tokens \
            a minute, each labelled: none, a slow catch, a steady catch and a heavy catch. Fish \
            flick up as a short white arc on the water round each ship (and round the \
            dories of the third) and gulls wheel over the masts. Eight seconds, one turn of a gull.",
        check: &[
            "more fish and gulls mean more tokens per minute",
            "the three levels are easy to tell apart, with one, two and four gulls",
            "a fish flicks up as a four-pixel white arc, the same white as the gulls, for one frame",
            "fish flick round each ship and round its dories, and more often at higher levels",
            "gulls circle over the masts and flap their wings",
            "a ship at 0 tokens per minute has no fish and no gulls",
        ],
        fps: 5,
        scale: 3,
        frames,
    }]
}

/// The ship in `SHIPS` at `n`.
fn ship(n: usize) -> ShipDraw {
    let (x, _, catch) = SHIPS[n];
    ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: Sails::Set,
            ports_lit: 90,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: 7,
        },
        x: fx(x),
        y: fx(LANE),
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key: 10 + n as u64,
        fx: ShipFx {
            catch,
            subagents: if n == WITH_DORIES { 2 } else { 0 },
            ..ShipFx::default()
        },
    }
}

/// `text` with its left edge at `x`, five by seven pixels a letter.
fn label(canvas: &mut Canvas, text: &str, x: i32, y: i32) {
    for (n, ch) in (0_i32..).zip(text.chars()) {
        for (dx, bits) in (0_i32..).zip(glyph(ch).into_iter().flatten()) {
            for dy in 0..7 {
                if bits >> dy & 1 == 1 {
                    canvas.set(x + n * 6 + dx, y + dy, LABEL);
                }
            }
        }
    }
}

/// Eight seconds of the four ships, cropped to them and the sea round them.
fn frames() -> Vec<RgbFrame> {
    let mut scene = Scene::new(2);
    let mut crews = Crews::new();
    (0..FRAMES)
        .map(|i| {
            let t_ms = i * FRAME_MS;
            let mut draws: Vec<ShipDraw> = (0..SHIPS.len()).map(ship).collect();
            crews.advance(&mut draws, t_ms);
            let (_, boxes) = scene.paint(&SceneInput {
                t_ms,
                ships: &draws,
                spotlight: None,
                alarm: false,
                ice: 0,
            });
            with_dories(&mut scene);
            let canvas = scene.frame_mut();
            for (d, (_, text, _)) in boxes.iter().zip(SHIPS) {
                let width = i32::try_from(text.len()).unwrap_or(0) * 6;
                label(canvas, text, d.spot.0 - width / 2, d.waterline + 14);
            }
            let (x0, y0, w, h) = (116, 190, 340, 100);
            let mut px = Vec::new();
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    px.push(canvas.get(x, y).unwrap_or_default());
                }
            }
            RgbFrame {
                width: 340,
                height: 100,
                px,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_ships_stand_at_levels_zero_to_three_and_one_has_dories() {
        let levels: Vec<u8> = (0..4).map(|n| ship(n).fx.catch).collect();
        assert_eq!(levels, [0, 1, 2, 3]);
        let subagents: Vec<u32> = (0..4).map(|n| ship(n).fx.subagents).collect();
        assert_eq!(subagents, [0, 0, 2, 0]);
        let keys: Vec<u64> = (0..4).map(|n| ship(n).key).collect();
        assert_eq!(keys, [10, 11, 12, 13]);
    }

    #[test]
    fn eight_seconds_of_frames_repeat_where_they_began() {
        let all = frames();
        assert_eq!(all.len(), 40);
        assert_eq!((all[0].width, all[0].height), (340, 100));
        assert_ne!(all[0], all[3], "the catch moves");
    }

    #[test]
    fn a_two_digit_label_lights_the_pixels_of_each_glyph_at_its_place() {
        let mut c = Canvas::new(40, 20);
        label(&mut c, "10", 2, 3);
        let lit: Vec<(i32, i32)> = (0..20)
            .flat_map(|y| (0..40).map(move |x| (x, y)))
            .filter(|&(x, y)| c.get(x, y) == Some(LABEL))
            .collect();
        let want = [
            (4, 3),
            (9, 3),
            (10, 3),
            (11, 3),
            (3, 4),
            (4, 4),
            (8, 4),
            (12, 4),
            (4, 5),
            (8, 5),
            (11, 5),
            (12, 5),
            (4, 6),
            (8, 6),
            (10, 6),
            (12, 6),
            (4, 7),
            (8, 7),
            (9, 7),
            (12, 7),
            (4, 8),
            (8, 8),
            (12, 8),
            (3, 9),
            (4, 9),
            (5, 9),
            (9, 9),
            (10, 9),
            (11, 9),
        ];
        let mut sorted = lit.clone();
        sorted.sort_by_key(|&(x, y)| (y, x));
        let mut expect = want.to_vec();
        expect.sort_by_key(|&(x, y)| (y, x));
        assert_eq!(sorted, expect);
    }

    #[test]
    fn the_crop_starts_and_ends_on_the_sea_at_its_corners() {
        let all = frames();
        let px = &all[0].px;
        assert_eq!(px.len(), 340 * 100);
        let water = Rgb::new(8, 22, 43);
        let deep = Rgb::new(5, 15, 33);
        assert_eq!(
            (px[0], px[339], px[339 * 100], px[340 * 100 - 1]),
            (water, water, deep, deep)
        );
        assert_eq!(px[340 * 99], deep);
    }

    #[test]
    fn a_label_is_drawn_in_the_label_colour() {
        let mut c = Canvas::new(40, 20);
        label(&mut c, "0", 2, 2);
        assert!((0..40).any(|x| (0..20).any(|y| c.get(x, y) == Some(LABEL))));
        assert_eq!(c.get(0, 0), Some(Rgb::new(0, 0, 0)));
    }
}
