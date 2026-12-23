//! Tests that the fish rack is in what the composer shows, in the cells or as a picture, stays
//! there through a new window size, and gives way to what lies over it.

use super::*;

/// A catch with every bar at a height of its own.
const CATCH: [u64; 8] = [8, 1, 0, 3, 5, 4, 2, 6];

fn frame(composer: &mut Composer, (cols, rows): (u16, u16)) -> Frame {
    let fleet = view(Vec::new());
    composer.compose(&input(&fleet, None), cols, rows)
}

/// The rack's picture among what `composer` shows over its last frame.
fn rack(composer: &mut Composer) -> Vec<ccworld_term::Sprite> {
    composer
        .sprites()
        .into_iter()
        .filter(|s| s.z == 0)
        .collect()
}

#[test]
fn the_rack_fills_from_the_next_frame_and_a_new_size_keeps_it() {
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

#[test]
fn as_a_picture_the_rack_leaves_the_cells_and_is_the_same_until_a_height_changes() {
    let size = (136, 40);
    let mut composer = Composer::new();
    composer.set_pictures(true);
    let empty = frame(&mut composer, size);
    let bare = rack(&mut composer);
    assert_eq!(bare.len(), 1);
    composer.set_catch(CATCH);
    assert_eq!(frame(&mut composer, size), empty, "no cell holds a bar");
    let full = rack(&mut composer);
    assert_ne!(full[0].picture, bare[0].picture);
    // The same heights from other amounts: the very same picture, so nothing is sent again.
    composer.set_catch(CATCH.map(|n| n * 1000 + u64::from(n > 0)));
    frame(&mut composer, size);
    assert!(std::sync::Arc::ptr_eq(
        &rack(&mut composer)[0].picture,
        &full[0].picture
    ));
    // Without pictures the same composer paints it into the cells.
    composer.set_pictures(false);
    assert_ne!(frame(&mut composer, size), empty);
    assert_eq!(rack(&mut composer), []);
}

#[test]
fn a_box_over_the_rack_takes_its_cells_from_the_picture() {
    let mut composer = Composer::new();
    composer.set_pictures(true);
    frame(&mut composer, (136, 40));
    assert_eq!(rack(&mut composer)[0].clip, None);
    composer.cover((0, 0, 136, 40));
    assert_eq!(rack(&mut composer), []);
}
