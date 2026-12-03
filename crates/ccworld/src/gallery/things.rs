//! The gallery entry for the lighthouse lamp: calm, then the red alarm pulse.
//!
//! Must not know: how the lamp or the land is drawn beyond the world module's calls.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::fixed::ONE;
use crate::world::geo::{LandMask, SNOW, View};
use crate::world::things::{paint_lamp, paint_things};

/// Frames per second; two seconds of alarm is `ALARM_FRAMES` of them.
const FPS: u16 = 6;
/// Frames of the calm lamp before the alarm starts.
const CALM_FRAMES: i32 = 4;
/// Frames of one whole two-second alarm cycle.
const ALARM_FRAMES: i32 = 12;
/// The window cropped around the lighthouse, in pixels: half width, rows above, rows below.
const CROP: (i32, i32, i32) = (56, 28, 52);

/// The lamp's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "lighthouse-lamp",
        title: "Lighthouse lamp",
        what_it_shows: "The lighthouse at night: four frames of the calm warm lamp, then one \
            whole two-second cycle of the red alarm light, bright on even seconds and dim on \
            odd ones.",
        check: &[
            "the calm lamp is a warm yellow glow around the lantern, with no red in it",
            "the alarm lamp is red, not orange or pink, and the lantern glass turns red too",
            "the red brightens and dims smoothly, once every two seconds, with no flicker",
            "the glow never goes out: the dim moment is still clearly lit",
            "the tower and the land do not change or move while the lamp pulses",
        ],
        fps: FPS,
        scale: 5,
        frames: lamp_frames,
    }]
}

/// The night scene with the things painted, the land filled with snow, and the lamp spot.
fn scene() -> (Canvas, View, (i32, i32)) {
    let view = View::new(2);
    let mask = LandMask::new(&view);
    let mut canvas = Canvas::new(view.w, view.h);
    canvas.rect((0, 0), (view.w - 1, view.h - 1), Rgb::new(10, 20, 40), 256);
    for y in view.hz + 1..=view.bottom {
        for x in 0..view.w {
            if mask.is_land(x, y) {
                canvas.set(x, y, SNOW);
            }
        }
    }
    let lamp = paint_things(&mut canvas, &view, &mask);
    (canvas, view, lamp)
}

/// Calm frames then a whole alarm cycle, each cropped around the lighthouse.
fn lamp_frames() -> Vec<RgbFrame> {
    let (base, view, lamp) = scene();
    let (half, above, below) = CROP;
    let (x0, y0) = (lamp.0 - half, lamp.1 - above);
    let (w, h) = (2 * half, above + below);
    let mut frames = Vec::new();
    for i in 0..CALM_FRAMES + ALARM_FRAMES {
        let mut canvas = base.clone();
        let alarm = i >= CALM_FRAMES;
        let t = (i - CALM_FRAMES).max(0) * 2 * ONE / ALARM_FRAMES;
        paint_lamp(&mut canvas, &view, lamp, alarm, t);
        let mut px = Vec::new();
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                px.push(canvas.get(x, y).unwrap_or_default());
            }
        }
        frames.push(RgbFrame {
            width: u16::try_from(w).unwrap_or(0),
            height: u16::try_from(h).unwrap_or(0),
            px,
        });
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::super::registry;
    use super::{ALARM_FRAMES, CALM_FRAMES, FPS, lamp_frames, scene};
    use super::{Rgb, SNOW};
    use crate::world::fixed::ONE;
    use crate::world::things::paint_lamp;

    #[test]
    fn the_scene_is_sea_at_its_corners_and_snow_on_land() {
        let (canvas, view, _) = scene();
        let sea = Rgb::new(10, 20, 40);
        assert_eq!(canvas.get(0, 0), Some(sea));
        assert_eq!(canvas.get(view.w - 1, view.h - 1), Some(sea));
        assert_eq!(canvas.get(0, view.bottom), Some(sea));
        assert!(canvas.pixels().contains(&SNOW));
    }

    #[test]
    fn the_alarm_cycle_is_two_seconds_at_the_entry_rate() {
        assert_eq!(ALARM_FRAMES, 2 * i32::from(FPS));
        let entry = registry().into_iter().find(|e| e.name == "lighthouse-lamp");
        assert_eq!(entry.map(|e| e.fps), Some(FPS));
    }

    #[test]
    fn the_middle_of_the_cycle_is_the_dim_phase() {
        let frames = lamp_frames();
        let (mut lit, view, lamp) = scene();
        paint_lamp(&mut lit, &view, lamp, true, ONE);
        let mid = usize::try_from(CALM_FRAMES + ALARM_FRAMES / 2).unwrap_or(0);
        let frame = &frames[mid];
        assert_eq!((frame.width, frame.height), (112, 80));
        let (x0, y0) = (lamp.0 - 56, lamp.1 - 28);
        for (i, px) in frame.px.iter().enumerate() {
            let x = i32::try_from(i % 112).unwrap_or(0);
            let y = i32::try_from(i / 112).unwrap_or(0);
            assert_eq!(lit.get(x0 + x, y0 + y), Some(*px), "{x},{y}");
        }
    }

    #[test]
    fn the_entry_has_a_calm_part_and_a_whole_alarm_cycle() {
        let frames = lamp_frames();
        let n = usize::try_from(CALM_FRAMES + ALARM_FRAMES).unwrap_or(0);
        assert_eq!(frames.len(), n);
        assert_eq!(frames[0], frames[1], "the calm lamp is steady");
        assert_ne!(frames[3], frames[4], "the alarm starts");
        assert_ne!(frames[4], frames[7], "the alarm pulses");
    }
}
