//! A scene whose frame already holds the sea of the step does not write it there again when it
//! builds its base. Frames, and what a reader of the frame is told, must be those of a scene
//! that writes it every time.

use ccworld_term::Rgb;

use super::super::super::canvas::{Canvas, Seen};
use super::super::super::geo::View;
use super::super::super::ship::Rig;
use super::super::{Scene, SceneInput};
use super::ship_at;

/// A scene of `view` that paints the sea `lead_ms` ahead, with `always_unpack` as given.
fn scene(view: View, lead_ms: u64, always_unpack: bool) -> Scene {
    let mut scene = Scene::for_view(view);
    scene.paint_sea_ahead(lead_ms);
    scene.always_unpack = always_unpack;
    scene
}

/// The changes of `frame` for a reader that was told `seen`, as one flag for each block of the
/// grid, across and down.
fn flags(frame: &Canvas, seen: Option<Seen>) -> Vec<bool> {
    let changes = frame.changes(seen).unwrap();
    let across = usize::try_from((frame.width() + 7) / 8).unwrap();
    let down = usize::try_from((frame.height() + 3) / 4).unwrap();
    (0..down)
        .flat_map(|row| (0..across).map(move |at| (row, at)))
        .map(|(row, at)| changes.block(row, at))
        .collect()
}

/// A small generator of the same numbers every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
}

#[test]
fn the_frames_and_changes_equal_those_of_a_scene_that_always_writes_the_sea() {
    // The first two are not a whole number of blocks across or down.
    for (n, (cols, rows)) in [(301u16, 101u16), (317, 103)].into_iter().enumerate() {
        let view = View::sized(cols, rows);
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15 + n as u64);
        let lead = [0, 300, 1_500, 3_900][n % 4];
        let (mut fast, mut slow) = (scene(view, lead, false), scene(view, lead, true));
        let (mut seen_fast, mut seen_slow) = (
            fast.frame_mut().take_changes(),
            slow.frame_mut().take_changes(),
        );
        let mut t_ms = 0u64;
        let mut ice = 0u16;
        for frame in 0..40u64 {
            // Steady frames, frames inside a step, frames that cross one and some that skip
            // several, and now and then the clock going back.
            t_ms = match dice.next(8) {
                0 => t_ms.saturating_sub(dice.next(6_000)),
                1..=3 => t_ms + dice.next(500),
                4..=5 => t_ms + 500 + dice.next(3_900),
                _ => t_ms + 4_000 + dice.next(9_000),
            };
            if dice.next(4) == 0 {
                ice = [0, 100, 400, 1_000, 1_024][usize::try_from(dice.next(5)).unwrap()];
            }
            let ships = [ship_at(&view, (60, view.h - 60), Rig::Ship, 1)];
            let input = SceneInput {
                t_ms,
                ships: &ships[..usize::try_from(dice.next(2)).unwrap()],
                spotlight: None,
                alarm: dice.next(3) == 0,
                ice,
            };
            let tag = format!("{cols}x{rows} frame {frame} at {t_ms} ms, ice {ice}");
            fast.paint(&input);
            slow.paint(&input);
            assert!(fast.frame() == slow.frame(), "pixels {tag}");
            assert_eq!(
                flags(fast.frame(), seen_fast),
                flags(slow.frame(), seen_slow),
                "blocks {tag}"
            );
            let mut held_fast = Canvas::new(view.w, view.h);
            let mut held_slow = Canvas::new(view.w, view.h);
            fast.base.put_into(&mut held_fast);
            slow.base.put_into(&mut held_slow);
            assert!(held_fast == held_slow, "base {tag}");
            // What a label does: draws over the picture before it is read.
            for scene in [&mut fast, &mut slow] {
                let top = i32::try_from(frame).unwrap() * 7 % view.h;
                scene
                    .frame_mut()
                    .rect((0, top), (view.w - 1, top + 3), Rgb::new(9, 9, 9), 128);
            }
            seen_fast = fast.frame_mut().take_changes();
            seen_slow = slow.frame_mut().take_changes();
        }
        assert!(
            fast.unpacks_skipped > 3,
            "{cols}x{rows}: {}",
            fast.unpacks_skipped
        );
        assert_eq!(slow.unpacks_skipped, 0);
    }
}

#[test]
fn a_build_is_skipped_exactly_when_the_sea_was_painted_into_the_frame_in_the_same_paint() {
    let view = View::sized(301, 101);
    let mut scene = scene(view, 300, false);
    // Time, ice and how many builds had skipped the unpack after the paint.
    let frames = [
        // The first step: painted by this paint.
        (0, 0, 1),
        // Inside a step.
        (200, 0, 1),
        // Painted ahead, which builds nothing.
        (3_800, 0, 1),
        // The step turns on a sea painted in the frame before.
        (4_000, 0, 1),
        // New ice on a sea that is held.
        (4_200, 600, 1),
        // New ice on a frame that painted ahead: the sea comes back into the frame.
        (7_800, 1_000, 2),
        // The step turns on the sea painted in this paint.
        (8_000, 1_000, 3),
    ];
    for (t_ms, ice, skipped) in frames {
        let input = SceneInput {
            t_ms,
            ships: &[],
            spotlight: None,
            alarm: false,
            ice,
        };
        scene.paint(&input);
        assert_eq!(scene.unpacks_skipped, skipped, "at {t_ms} ms");
    }
}

/// Paints `lead_a` and `lead_b` scenes of `cols` x `rows` over `steps` sea steps, a tick every
/// 200 ms with ships, ice and the alarm changing, and asserts that every frame, the base and the
/// blocks told to a reader are the same.
fn equal_for_leads(cols: u16, rows: u16, steps: u64, lead_a: u64, lead_b: u64) {
    let view = View::sized(cols, rows);
    let (mut a, mut b) = (scene(view, lead_a, false), scene(view, lead_b, false));
    let (mut seen_a, mut seen_b) = (a.frame_mut().take_changes(), b.frame_mut().take_changes());
    for tick in 0..steps * 20 {
        let t_ms = tick * 200;
        let ships = [ship_at(&view, (60, view.h - 60), Rig::Ship, 1)];
        let input = SceneInput {
            t_ms,
            ships: &ships[..usize::from(tick % 3 != 0)],
            spotlight: None,
            alarm: tick % 7 == 0,
            ice: [0, 0, 600, 600, 1_000][usize::try_from(tick / 10 % 5).unwrap()],
        };
        a.paint(&input);
        b.paint(&input);
        let tag = format!("{cols}x{rows} at {t_ms} ms");
        assert!(a.frame() == b.frame(), "pixels {tag}");
        // Only a scene large enough to track its frame tells a reader of blocks.
        if a.takes_blocks_back() {
            let (told_a, told_b) = (flags(a.frame(), seen_a), flags(b.frame(), seen_b));
            assert_eq!(told_a, told_b, "blocks {tag}");
        }
        let (mut held_a, mut held_b) = (Canvas::new(view.w, view.h), Canvas::new(view.w, view.h));
        a.base.put_into(&mut held_a);
        b.base.put_into(&mut held_b);
        assert!(held_a == held_b, "base {tag}");
        seen_a = a.frame_mut().take_changes();
        seen_b = b.frame_mut().take_changes();
    }
    // The scene without a lead paints and builds in one paint at every step but the first
    // and the ones that only thaw ice; the other did so only when the unpack was needed.
    assert!(a.unpacks_skipped > b.unpacks_skipped, "{cols}x{rows}");
}

#[test]
fn a_680_by_200_scene_without_a_lead_draws_the_frames_of_one_with_a_lead() {
    assert!(scene(View::sized(680, 200), 0, false).takes_blocks_back());
    equal_for_leads(680, 200, 3, 0, 300);
}

#[test]
fn a_136_by_40_scene_without_a_lead_draws_the_frames_of_one_with_a_lead() {
    assert!(!scene(View::sized(136, 40), 0, false).takes_blocks_back());
    equal_for_leads(136, 40, 3, 0, 300);
}
