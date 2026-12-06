//! Gallery entry for a compaction: red gun ports sweep dark from bow to stern, hold dark,
//! then show the new, lower context.
//!
//! Must not know: how a compaction is detected.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fleet_draw::{ShipDraw, paint_fleet};
use crate::world::geo::View;
use crate::world::ship::{LANTERN_DONE, Rig, Sails, ShipLook};

/// Milliseconds between frames: the main loop's five a second.
pub(super) const FRAME_MS: u64 = 200;
/// Frames in the story, 2 s.
pub(super) const FRAMES: u64 = 10;
/// Ports lit before the compaction (95%): red.
const BEFORE: u16 = 243;
/// Ports lit after it (20%).
const AFTER: u16 = 51;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "compaction-sweep",
        title: "Compaction sweep",
        what_it_shows: "A ship with red gun ports at 95% compacts: the lit ports go dark in a \
            quick sweep, the ship stays where it is, and then a fifth of the ports light amber \
            for the new, lower context.",
        check: &[
            "the ports go dark in a quick sweep from bow to stern",
            "the ship stays where it is",
            "afterwards the lit ports match the new, lower context",
            "red ports sweep dark too",
        ],
        fps: 5,
        scale: 6,
        frames,
    }]
}

/// The ship as frame `i` shows it: the compaction lands on frame 1.
fn ship(view: &View, i: u64) -> ShipDraw {
    let (x, y) = view.to_world(180, 190);
    let since = i.checked_sub(1).map(|n| n * FRAME_MS);
    ShipDraw {
        look: ShipLook {
            rig: Rig::Ship,
            sails: Sails::Set,
            ports_lit: if since.is_some() { AFTER } else { BEFORE },
            ports_red: since.is_none(),
            flag: None,
            masthead: Some(LANTERN_DONE),
            seed: 5,
        },
        x,
        y,
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key: 5,
        fx: ShipFx {
            compacted_ms: since,
            pre_lit: BEFORE,
            ..ShipFx::default()
        },
    }
}

/// The story as frames.
fn frames() -> Vec<RgbFrame> {
    let view = View::new(2);
    (0..FRAMES)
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
            paint_fleet(&mut canvas, &view, &[ship(&view, i)], 0);
            let mut px = Vec::new();
            for y in 140..200 {
                for x in 150..220 {
                    px.push(canvas.get(x, y).unwrap_or_default());
                }
            }
            RgbFrame {
                width: 70,
                height: 60,
                px,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crop_shows_the_sea_gradient_from_the_row_below_the_horizon() {
        let px = &frames()[0].px;
        assert_eq!(px[0], Rgb::new(15, 30, 57));
        assert_eq!(px[59 * 70], Rgb::new(13, 26, 51));
    }

    #[test]
    fn the_ship_changes_through_the_sweep_and_then_holds_its_new_ports() {
        let all = frames();
        assert_eq!(all.len(), 10);
        assert_ne!(all[0], all[3]);
        assert_ne!(all[3], all[5]);
        assert_ne!(all[5], all[9]);
        assert_eq!(all[8], all[9]);
    }
}
