//! The gallery entry for the lighthouse lamp: calm, then one whole turn of the red alarm beam.
//!
//! Must not know: how the lamp or the land is drawn beyond the world module's calls.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::fixed::ONE;
use crate::world::geo::{LandMask, SNOW, View};
use crate::world::things::{paint_lamp, paint_things};

/// Frames per second; eight seconds of alarm is `ALARM_FRAMES` of them.
const FPS: u16 = 6;
/// Frames of the calm lamp before the alarm starts.
pub(super) const CALM_FRAMES: i32 = 6;
/// Frames of one whole eight-second turn of the beam.
const ALARM_FRAMES: i32 = 48;
/// The window cropped around the lighthouse, in pixels: rows above and rows below the lamp
/// (the whole width is kept, because at this size the shafts reach 0.4 of it each way).
const CROP: (i32, i32) = (50, 90);
/// Stand-in hulls on the sea (x, y, width) so the beam can be seen passing over ships.
const HULLS: [(i32, i32, i32); 3] = [(150, 128, 14), (400, 118, 14), (330, 140, 14)];

/// The lamp's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "lighthouse-lamp",
        title: "Lighthouse lamp",
        what_it_shows: "The lighthouse at night: a second of the calm warm lamp, then one whole \
            eight-second turn of the red alarm beam: two opposite shafts, flattened like the \
            spotlight pool, sweeping over the island and the sea.",
        check: &[
            "the calm lamp is a warm yellow glow around the lantern, with no red in it",
            "the alarm shows two opposite red shafts from the lantern, which stays bright red",
            "the beam makes one full turn in sixteen half-second jumps, with no jump at the loop point",
            "the island and the stand-in hulls on the sea stay visible under the beam",
            "the shafts are red, not pink, and flattened like the spotlight pool",
        ],
        fps: FPS,
        scale: 2,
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
    for (x, y, w) in HULLS {
        canvas.rect((x, y), (x + w, y + 3), Rgb::new(70, 52, 40), 256);
    }
    let lamp = paint_things(&mut canvas, &view, &mask);
    (canvas, view, lamp)
}

/// Calm frames then a whole turn of the beam, each cropped around the lighthouse.
fn lamp_frames() -> Vec<RgbFrame> {
    let (base, view, lamp) = scene();
    let (above, below) = CROP;
    let (x0, y0) = (0, lamp.1 - above);
    let (w, h) = (view.w, above + below);
    let mut frames = Vec::new();
    for i in 0..CALM_FRAMES + ALARM_FRAMES {
        let mut canvas = base.clone();
        let alarm = i >= CALM_FRAMES;
        let t = (i - CALM_FRAMES).max(0) * 8 * ONE / ALARM_FRAMES;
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
    fn the_turn_is_eight_seconds_at_the_entry_rate() {
        assert_eq!(ALARM_FRAMES, 8 * i32::from(FPS));
        let entry = registry().into_iter().find(|e| e.name == "lighthouse-lamp");
        assert_eq!(entry.map(|e| e.fps), Some(FPS));
    }

    #[test]
    fn the_middle_of_the_turn_is_the_half_turn_frame() {
        let frames = lamp_frames();
        let (mut lit, view, lamp) = scene();
        paint_lamp(&mut lit, &view, lamp, true, 4 * ONE);
        let mid = usize::try_from(CALM_FRAMES + ALARM_FRAMES / 2).unwrap_or(0);
        let frame = &frames[mid];
        let w = usize::from(frame.width);
        assert_eq!(
            (i32::from(frame.width), i32::from(frame.height)),
            (view.w, 140)
        );
        let y0 = lamp.1 - 50;
        for (i, px) in frame.px.iter().enumerate() {
            let x = i32::try_from(i % w).unwrap_or(0);
            let y = i32::try_from(i / w).unwrap_or(0);
            assert_eq!(lit.get(x, y0 + y), Some(*px), "{x},{y}");
        }
    }

    #[test]
    fn the_entry_has_a_calm_part_and_a_whole_turn_that_closes() {
        let frames = lamp_frames();
        let n = usize::try_from(CALM_FRAMES + ALARM_FRAMES).unwrap_or(0);
        assert_eq!(frames.len(), n);
        assert_eq!(frames[0], frames[1], "the calm lamp is steady");
        let first = usize::try_from(CALM_FRAMES).unwrap_or(0);
        assert_ne!(frames[first - 1], frames[first], "the alarm starts");
        assert_eq!(
            frames[first],
            frames[first + 2],
            "the beam holds half a second"
        );
        assert_ne!(frames[first], frames[first + 3], "the beam jumps");
        let (mut again, view, lamp) = scene();
        paint_lamp(&mut again, &view, lamp, true, 8 * ONE);
        assert_eq!(again.get(view.w / 2 + 100, lamp.1), {
            let w = usize::from(frames[first].width);
            let y = usize::try_from(50).unwrap_or(0);
            frames[first]
                .px
                .get(y * w + usize::try_from(view.w / 2 + 100).unwrap_or(0))
                .copied()
        });
    }
}
