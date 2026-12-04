//! Gallery entry for the sea ice: the share climbing to full, held, then reset and thawing.
//!
//! Must not know: what the share measures, or how the ice is painted beyond `Scene`'s calls.

use super::{Entry, RgbFrame};
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{FLAG_BLOCKED, LANTERN_DONE, Rig, Sails, ShipLook};

/// Frames per second: the main loop's rate.
const FPS: u16 = 5;
/// Frames each step of the climb is held.
const STEP_FRAMES: u64 = 3;
/// Steps of the climb: 0 to 1000 in hundreds.
const STEPS: u64 = 11;
/// Frames the full ice is held before the reset.
const HOLD_FRAMES: u64 = 10;
/// Frames after the reset: the four-second thaw and a second of open water.
const THAW_FRAMES: u64 = 25;

/// A few ships: two on the fishing grounds, one at anchor, one waiting at the pier, as
/// (world x, world y, rig, sails).
const FLEET: [(i32, i32, Rig, Sails); 4] = [
    (-12, 70, Rig::Ship, Sails::Set),
    (290, 52, Rig::Brig, Sails::Set),
    (120, 28, Rig::Sloop, Sails::Furled),
    (30, 100, Rig::Brig, Sails::Half),
];

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "sea-ice",
        title: "Sea ice",
        what_it_shows: "The coarse harbour with the share of the limit used climbing from 0 to \
            1000 in steps of 100, held at full for two seconds, then reset to 0: the ice thaws \
            back over four seconds in ten steps, breaking up into floes.",
        check: &[
            "the ice closes in from the edges of the sea, never on land or above the horizon",
            "more ice means more of the limit used: each step pushes the edge further in",
            "at full the fishing ships sit in the ice, while the harbour, pier and anchorage stay open",
            "the edge is ragged but still: it never shimmers while the share holds",
            "on reset the ice breaks up into loose floes that thin out and thaw back to open sea",
        ],
        fps: FPS,
        scale: 3,
        frames: climb_and_thaw,
    }]
}

/// The share shown to the scene in frame `i`.
fn share_at(i: u64) -> u16 {
    let step = (i / STEP_FRAMES).min(STEPS - 1);
    if i < STEPS * STEP_FRAMES + HOLD_FRAMES {
        u16::try_from(step * 100).unwrap_or(0)
    } else {
        0
    }
}

/// The fleet to draw.
fn fleet() -> Vec<ShipDraw> {
    (1..)
        .zip(FLEET)
        .map(|(seed, (x, y, rig, sails))| ShipDraw {
            look: ShipLook {
                rig,
                sails,
                ports_lit: 150,
                ports_red: false,
                flag: matches!(sails, Sails::Half).then_some(FLAG_BLOCKED),
                masthead: matches!(sails, Sails::Furled).then_some(LANTERN_DONE),
                seed,
            },
            x: fx(x),
            y: fx(y),
            mirror: x > 136,
            wake: matches!(sails, Sails::Set),
            cable: matches!(sails, Sails::Furled),
            phase: 300 * i32::try_from(seed).unwrap_or(0),
            key: seed,
            fx: ShipFx::default(),
        })
        .collect()
}

/// Every frame of the climb, the hold and the thaw, at five a second.
fn climb_and_thaw() -> Vec<RgbFrame> {
    let mut scene = Scene::new(1);
    let ships = fleet();
    (0..STEPS * STEP_FRAMES + HOLD_FRAMES + THAW_FRAMES)
        .map(|i| {
            let input = SceneInput {
                t_ms: i * 200,
                ships: &ships,
                spotlight: None,
                alarm: false,
                ice: share_at(i),
            };
            let c = scene.paint(&input).0;
            RgbFrame {
                width: u16::try_from(c.width()).unwrap_or(0),
                height: u16::try_from(c.height()).unwrap_or(0),
                px: c.pixels().to_vec(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use ccworld_term::Rgb;

    use super::{HOLD_FRAMES, STEP_FRAMES, STEPS, THAW_FRAMES, climb_and_thaw, share_at};

    /// Pixels of the pack's fill colour in a frame.
    fn pack(f: &super::RgbFrame) -> usize {
        f.px.iter()
            .filter(|&&p| p == Rgb::new(196, 212, 234))
            .count()
    }

    #[test]
    fn the_share_climbs_in_hundreds_holds_and_resets() {
        assert_eq!(share_at(0), 0);
        assert_eq!(share_at(STEP_FRAMES), 100);
        assert_eq!(share_at(STEPS * STEP_FRAMES - 1), 1000);
        assert_eq!(share_at(STEPS * STEP_FRAMES + HOLD_FRAMES - 1), 1000);
        assert_eq!(share_at(STEPS * STEP_FRAMES + HOLD_FRAMES), 0);
    }

    #[test]
    fn the_ice_grows_with_each_step_and_thaws_away_after_the_reset() {
        let frames = climb_and_thaw();
        let n = |f: u64| usize::try_from(f).unwrap_or(0);
        assert_eq!(
            frames.len(),
            n(STEPS * STEP_FRAMES + HOLD_FRAMES + THAW_FRAMES)
        );
        let climb: Vec<usize> = (0..STEPS)
            .map(|s| pack(&frames[n(s * STEP_FRAMES)]))
            .collect();
        assert_eq!(climb[0], 0);
        assert!(climb.windows(2).all(|w| w[0] < w[1]), "{climb:?}");
        let reset = n(STEPS * STEP_FRAMES + HOLD_FRAMES);
        let (held, mid) = (pack(&frames[reset - 1]), pack(&frames[reset + 10]));
        assert!(held > mid && mid > 0, "{held} {mid}");
        assert_eq!(pack(&frames[frames.len() - 1]), 0, "open sea at the end");
    }
}
