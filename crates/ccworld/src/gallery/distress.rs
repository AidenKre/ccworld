//! Gallery entry for an errored ship: it fires a flare, burns where it lies, and the fire goes
//! out when the session works again.
//!
//! Must not know: how the model decides an error has cleared.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fixed::Fx;
use crate::world::fleet_draw::{ShipDraw, paint_fleet};
use crate::world::geo::View;
use crate::world::ship::{FLAG_ERROR, LANTERN_DONE, Rig, Sails, ShipLook};

/// Milliseconds between frames: the main loop's five a second.
const FRAME_MS: i32 = 200;
/// Frames working before the error.
const LEAD: i32 = 5;
/// Frames on fire, 9 s: the flare and then more than 8 s of burning.
const BURN: i32 = 45;
/// Frames working again after the fire.
const TAIL: i32 = 10;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "flare-fire",
        title: "Flare and fire",
        what_it_shows: "A working ship errors: it fires a red flare that rises, falls and fades, \
            then burns where it lies for eight seconds, until the session works again and the fire \
            goes out: three clusters of flame, two tongues each, that stand on the deck and \
            rise and fall with the hull, with sparks and smoke above them, firelight on the \
            hull and sails, and a shimmering glow on the water.",
        check: &[
            "the flare is obvious and red, and rises well above the masts before it falls",
            "the ship then burns where it lies, with three clusters of two tongues each, gold at the heart and red at the edge, that climb the sails and reshape every 400 ms, with a spark and a puff of smoke rising from each",
            "the flames stand on the deck and rise and fall with the hull as it bobs, while the shimmering glow stays on the water; a warm firelight tints the hull and sails, and bare sail shows between the clusters",
            "the ship never burns down or loses its shape: hull, masts and sails stay as they were, only lit",
            "the fire stops when the session works again",
            "no spotlight falls on the burning ship",
        ],
        fps: 5,
        scale: 3,
        frames,
    }]
}

/// Whether frame `i` is in the error, and how long the error has lasted by then.
fn story(i: i32) -> (bool, Option<u64>) {
    let burning = (LEAD..LEAD + BURN).contains(&i);
    let since = u64::try_from((i - LEAD) * FRAME_MS).ok();
    (burning, since.filter(|_| burning))
}

/// The scene time of frame `i`, in 1/256 s.
fn clock(i: i32) -> Fx {
    i * FRAME_MS * 256 / 1000
}

/// The ship, in its error dress when `burning`: half sails and a red flag; red ports are for
/// a context at 90% or more, which this ship does not have.
fn ship(view: &View, burning: bool, error_ms: Option<u64>) -> ShipDraw {
    let (x, y) = view.to_world(180, 190);
    ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: if burning { Sails::Half } else { Sails::Set },
            ports_lit: 150,
            ports_red: false,
            flag: burning.then_some(FLAG_ERROR),
            masthead: Some(LANTERN_DONE),
            seed: 5,
        },
        x,
        y,
        mirror: false,
        wake: !burning,
        cable: false,
        phase: 0,
        key: 5,
        fx: ShipFx {
            error_ms,
            ..ShipFx::default()
        },
    }
}

/// The story as frames: the ship working, erroring, burning, then working again.
fn frames() -> Vec<RgbFrame> {
    let view = View::new(2);
    (0..LEAD + BURN + TAIL)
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
            let (burning, since) = story(i);
            paint_fleet(&mut canvas, &view, &[ship(&view, burning, since)], clock(i));
            let mut px = Vec::new();
            for y in 20..200 {
                for x in 100..260 {
                    px.push(canvas.get(x, y).unwrap_or_default());
                }
            }
            RgbFrame {
                width: 160,
                height: 180,
                px,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many pixels of `f` are warm and bright: flare, flame.
    fn fiery(f: &RgbFrame) -> usize {
        f.px.iter()
            .filter(|p| p.r > 200 && p.g < 230 && p.b < 130)
            .count()
    }

    #[test]
    fn the_ship_burns_between_the_error_and_the_return_to_work() {
        let all = frames();
        let n = |i: i32| usize::try_from(i).unwrap_or(0);
        assert_eq!(all.len(), n(LEAD + BURN + TAIL));
        assert_eq!(fiery(&all[0]), fiery(&all[n(LEAD + BURN + TAIL - 1)]));
        assert!(fiery(&all[n(LEAD + 6)]) > fiery(&all[0]));
        assert!(fiery(&all[n(LEAD + BURN - 1)]) > fiery(&all[0]));
        assert_ne!(all[n(LEAD + BURN - 1)], all[n(LEAD + BURN)]);
    }

    #[test]
    fn the_story_times_the_error_from_the_first_burning_frame() {
        assert_eq!(story(LEAD - 1), (false, None));
        assert_eq!(story(LEAD), (true, Some(0)));
        assert_eq!(story(LEAD + 3), (true, Some(600)));
        assert_eq!(story(LEAD + BURN - 1), (true, Some(8_800)));
        assert_eq!(story(LEAD + BURN), (false, None));
        assert_eq!(story(0), (false, None));
        assert_eq!(clock(0), 0);
        assert_eq!(clock(5), 256);
    }

    #[test]
    fn the_ship_burns_in_its_error_dress_and_sails_calm_otherwise() {
        let view = View::new(2);
        let hot = ship(&view, true, Some(600));
        assert_eq!(hot.look.sails, Sails::Half);
        assert!(!hot.look.ports_red);
        assert_eq!(hot.look.flag, Some(FLAG_ERROR));
        assert!(!hot.wake);
        assert_eq!(hot.fx.error_ms, Some(600));
        let calm = ship(&view, false, None);
        assert_eq!(calm.look.sails, Sails::Set);
        assert_eq!(calm.look.flag, None);
        assert!(calm.wake);
        assert_eq!(calm.fx.error_ms, None);
    }
}
