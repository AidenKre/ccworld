//! Gallery entry for frozen ships: three anchored ships freeze over when the plan limit is
//! reached, are held frozen, and clear when the limit resets.
//!
//! Must not know: how the model decides a limit has been reached or has reset.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fixed::Fx;
use crate::world::fleet_draw::{ShipDraw, paint_fleet};
use crate::world::geo::View;
use crate::world::ship::{LANTERN_DONE, Rig, Sails, ShipLook};

/// Milliseconds between frames: the main loop's five a second.
const FRAME_MS: i32 = 200;
/// Frames before the limit, the ships bobbing at anchor.
const LEAD: i32 = 5;
/// Frames freezing over, 3 s.
const FREEZE: i32 = 15;
/// Frames held frozen after that, 2 s.
pub(super) const HOLD: i32 = 10;
/// Frames after the reset.
const TAIL: i32 = 10;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "freeze-over",
        title: "Freeze-over",
        what_it_shows: "Three anchored ships, one of each rig, bob at their cables until the \
            plan limit is reached: frost creeps over hull and rigging, icicles hang from the \
            rail and an ice collar locks the waterline over three seconds. They stay frozen \
            and still for two seconds, then the limit resets and they clear.",
        check: &[
            "the ships clearly freeze: hull, rails, yards and sail tops turn pale blue-white",
            "they stop bobbing once frozen, and the water line stays put",
            "the frost and icicles read as ice, not as snow on the sails only",
            "the icicles and the ice collar at the waterline appear as the freeze takes hold",
            "everything clears when the limit resets, and the ships bob again",
            "it looks nothing like the fire: cold, still and pale, with no red or orange",
        ],
        fps: 5,
        scale: 3,
        frames,
    }]
}

/// How long frame `i` has been frozen, or `None` outside the freeze.
fn frozen_ms(i: i32) -> Option<u64> {
    let held = (LEAD..LEAD + FREEZE + HOLD).contains(&i);
    let ms = u64::try_from((i - LEAD) * FRAME_MS).ok();
    ms.filter(|_| held)
}

/// The scene time of frame `i`, in 1/256 s.
fn clock(i: i32) -> Fx {
    i * FRAME_MS * 256 / 1000
}

/// Whether the story's last frame can be its first: the cleared ships are back on the rows
/// they bobbed to at the start, with the bob turning at `rate`. Everything else about the two
/// frames is the same.
#[cfg(test)]
pub(super) fn closes(rate: Fx) -> bool {
    use crate::world::fleet_draw::bob_row;
    let view = View::new(2);
    let last = LEAD + FREEZE + HOLD + TAIL - 1;
    ships(&view, None).iter().all(|s| {
        bob_row(rate, view.k, s.phase, clock(0)) == bob_row(rate, view.k, s.phase, clock(last))
    })
}

/// The three anchored ships, frozen for `frozen_ms`.
fn ships(view: &View, frozen_ms: Option<u64>) -> Vec<ShipDraw> {
    [
        (Rig::Sloop, 70, 0),
        (Rig::Brig, 140, 700),
        (Rig::Ship, 220, 1300),
    ]
    .into_iter()
    .map(|(rig, x, phase)| {
        let (wx, wy) = view.to_world(x, 150);
        ShipDraw {
            look: ShipLook {
                rig,
                sails: Sails::Furled,
                ports_lit: 150,
                ports_red: false,
                flag: None,
                masthead: Some(LANTERN_DONE),
                seed: 7,
            },
            x: wx,
            y: wy,
            mirror: false,
            wake: false,
            cable: true,
            phase,
            key: u64::try_from(phase).unwrap_or(0),
            fx: ShipFx {
                frozen_ms,
                ..ShipFx::default()
            },
        }
    })
    .collect()
}

/// The story as frames: bobbing, freezing over, held, then cleared.
fn frames() -> Vec<RgbFrame> {
    let view = View::new(2);
    (0..LEAD + FREEZE + HOLD + TAIL)
        .map(|i| {
            let mut canvas = Canvas::new(view.w, view.h);
            canvas.vgrad(
                0,
                view.hz + 1,
                &[(0, Rgb::new(10, 16, 36)), (256, Rgb::new(28, 40, 70))],
            );
            canvas.vgrad(
                view.hz + 1,
                view.h,
                &[(0, Rgb::new(18, 36, 66)), (256, Rgb::new(8, 18, 38))],
            );
            paint_fleet(&mut canvas, &view, &ships(&view, frozen_ms(i)), clock(i));
            let mut px = Vec::new();
            for y in 40..200 {
                for x in 10..330 {
                    px.push(canvas.get(x, y).unwrap_or_default());
                }
            }
            RgbFrame {
                width: 320,
                height: 160,
                px,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::frost::FREEZE_MS;

    /// How many pixels of `f` are pale and bluish: frost, icicles, floe.
    fn icy(f: &RgbFrame) -> usize {
        f.px.iter()
            .filter(|p| p.b > 200 && p.r > 140 && p.b >= p.r)
            .count()
    }

    #[test]
    fn the_ships_freeze_over_hold_and_clear() {
        let all = frames();
        let n = |i: i32| usize::try_from(i).unwrap_or(0);
        assert_eq!(all.len(), n(LEAD + FREEZE + HOLD + TAIL));
        let (first, last) = (&all[0], &all[n(LEAD + FREEZE + HOLD + TAIL - 1)]);
        assert_eq!(icy(first), icy(last));
        assert!(icy(&all[n(LEAD + FREEZE)]) > icy(&all[n(LEAD + 8)]));
        assert!(icy(&all[n(LEAD + 8)]) > icy(first));
        assert_eq!(all[n(LEAD + FREEZE)], all[n(LEAD + FREEZE + HOLD - 1)]);
    }

    #[test]
    fn the_story_closes_when_the_bob_brings_each_hull_back_to_its_row() {
        use crate::world::fleet_draw::BOB_RATE;
        assert!(closes(BOB_RATE));
        // The three-second bob left the last frame on other rows than the first.
        assert!(!closes(536));
    }

    #[test]
    fn the_story_times_the_freeze_from_its_first_frame() {
        assert_eq!(frozen_ms(LEAD - 1), None);
        assert_eq!(frozen_ms(LEAD), Some(0));
        assert_eq!(frozen_ms(LEAD + 5), Some(1_000));
        assert_eq!(frozen_ms(LEAD + FREEZE), Some(FREEZE_MS));
        assert_eq!(frozen_ms(LEAD + FREEZE + HOLD - 1), Some(4_800));
        assert_eq!(frozen_ms(LEAD + FREEZE + HOLD), None);
        assert_eq!(clock(5), 256);
    }

    #[test]
    fn three_anchored_ships_of_three_rigs_frozen_when_asked() {
        let view = View::new(2);
        let hot = ships(&view, Some(900));
        let rigs: Vec<Rig> = hot.iter().map(|s| s.look.rig).collect();
        assert_eq!(rigs, [Rig::Sloop, Rig::Brig, Rig::Ship]);
        assert!(hot.iter().all(|s| s.cable && s.fx.frozen_ms == Some(900)));
        assert!(ships(&view, None).iter().all(|s| s.fx.frozen_ms.is_none()));
    }
}
