//! Gallery entries for the ship sprite: the three rigs in each sail state, and the gun ports
//! filling as context grows.
//!
//! Must not know: sessions, or how the ships are placed on the sea.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::fixed::round;
use crate::world::ship::{FLAG_BLOCKED, LANTERN_DONE, Rig, Sails, ShipLook, hull_len, ship_sprite};

/// The sea behind the ships.
const SEA: Rgb = Rgb::new(24, 44, 76);
/// Width of one berth in the rigs picture, wide enough for the longest hull.
const BERTH: i32 = 56;
/// Picture height: the tallest rig plus a margin.
const HEIGHT: i32 = 44;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "ship-rigs",
            title: "Ship rigs",
            what_it_shows: "The three-masted ship, the brig and the sloop side by side, \
                first with every sail set, then half set, then furled.",
            check: &[
                "in the first frame, with every sail set, you can count three narrow stacks of sail on the ship, two broad ones on the brig and one big mainsail on the sloop",
                "every ship is upright, the stern at the left and the bowsprit at the right",
                "sails set shows the most canvas, half sails less, furled least",
                "each ship has a wooden hull with a lit stern lantern and a red pennant",
            ],
            fps: 1,
            scale: 6,
            frames: rigs,
        },
        Entry {
            name: "ship-gunports",
            title: "Ship gun ports",
            what_it_shows: "One ship while its context fills from empty to full, a signal \
                flag and the masthead lantern lit. The ports turn red near the end.",
            check: &[
                "no port is lit at the start and every port is lit at the end",
                "the ports light from the stern towards the bow",
                "the lit ports turn red only for the last frames",
                "the yellow flag and the gold masthead lantern stay lit throughout",
            ],
            fps: 4,
            scale: 8,
            frames: gunports,
        },
    ]
}

/// A ship's pixels pasted at `at` on `canvas`.
fn draw(canvas: &mut Canvas, len: i32, look: &ShipLook, at: (i32, i32)) {
    let s = ship_sprite(len, look);
    canvas.paste(s.sprite.pixels(), s.sprite.width(), at);
}

/// The canvas as a gallery frame.
fn frame(canvas: &Canvas) -> RgbFrame {
    RgbFrame {
        width: u16::try_from(canvas.width()).unwrap_or(0),
        height: u16::try_from(canvas.height()).unwrap_or(0),
        px: canvas.pixels().to_vec(),
    }
}

/// A ship's look with no ports lit and nothing flying.
fn plain(rig: Rig, sails: Sails) -> ShipLook {
    ShipLook {
        rig,
        sails,
        ports_lit: 0,
        ports_red: false,
        flag: None,
        masthead: None,
        seed: 3,
    }
}

/// Every rig with every sail state, bottoms level on one waterline.
fn rigs() -> Vec<RgbFrame> {
    [Sails::Set, Sails::Half, Sails::Furled]
        .into_iter()
        .map(|sails| {
            let mut c = Canvas::new(3 * BERTH, HEIGHT);
            c.rect((0, 0), (3 * BERTH - 1, HEIGHT - 1), SEA, 256);
            for (n, rig) in [Rig::Ship, Rig::Brig, Rig::Sloop].into_iter().enumerate() {
                let x = i32::try_from(n).unwrap_or(0) * BERTH + 4;
                let len = round(hull_len(rig));
                draw(&mut c, len, &plain(rig, sails), (x, 4));
            }
            frame(&c)
        })
        .collect()
}

/// One ship filling its ports, 0 to 100 percent of the context in sixteenths.
fn gunports() -> Vec<RgbFrame> {
    (0..=16)
        .map(|step| {
            let lit = step * 16;
            let look = ShipLook {
                ports_lit: lit,
                ports_red: lit >= 231,
                flag: Some(FLAG_BLOCKED),
                masthead: Some(LANTERN_DONE),
                ..plain(Rig::Ship, Sails::Half)
            };
            let mut c = Canvas::new(BERTH, HEIGHT);
            c.rect((0, 0), (BERTH - 1, HEIGHT - 1), SEA, 256);
            draw(&mut c, round(hull_len(Rig::Ship)), &look, (4, 4));
            frame(&c)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{gunports, rigs};

    #[test]
    fn the_rigs_entry_has_one_frame_per_sail_state() {
        let frames = rigs();
        assert_eq!(frames.len(), 3);
        assert_ne!(frames[0], frames[1]);
        assert_ne!(frames[1], frames[2]);
    }

    #[test]
    fn the_gunports_entry_runs_from_dark_to_red() {
        let frames = gunports();
        assert_eq!(frames.len(), 17);
        let reds = |i: usize| {
            let red = super::Rgb::new(230, 60, 50);
            frames[i].px.iter().filter(|&&p| p == red).count()
        };
        assert_eq!((reds(0), reds(8)), (0, 0));
        assert!(reds(16) >= 4);
        let flag = super::Rgb::new(255, 214, 60);
        let gold = super::Rgb::new(255, 214, 110);
        for f in &frames {
            let n = |c| f.px.iter().filter(|&&p| p == c).count();
            assert_eq!(
                (n(flag), n(gold)),
                (20, 5),
                "flag, stern and masthead lights"
            );
        }
    }
}
