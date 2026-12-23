//! Tests that the fish racks are in the composed picture and stay there through a new window
//! size.

use super::*;

/// A catch with every bar of the coarse view's rack at its own height.
const CATCH: [u64; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 4, 1, 0, 3, 2, 4, 1, 2];

fn frame(composer: &mut Composer, (cols, rows): (u16, u16)) -> Frame {
    let fleet = view(Vec::new());
    composer.compose(&input(&fleet, None), cols, rows)
}

#[test]
fn the_racks_fill_from_the_next_frame_and_a_new_size_keeps_them() {
    let (small, large) = ((136, 40), (272, 80));
    let mut composer = Composer::new();
    let empty = frame(&mut composer, small);
    composer.set_catch(CATCH);
    let filled = frame(&mut composer, small);
    assert_ne!(filled, empty);
    let resized = frame(&mut composer, large);
    let mut fresh = Composer::new();
    fresh.set_catch(CATCH);
    assert_eq!(resized, frame(&mut fresh, large));
    assert_ne!(resized, frame(&mut Composer::new(), large));
}
