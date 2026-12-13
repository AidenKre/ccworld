//! Tests of when a scene's frame notes its writes: only when it has cells enough to gain.

use super::*;

/// Whether the frame of a scene at `cols` x `rows` cells tracks its writes.
fn tracked(cols: u16, rows: u16) -> bool {
    Scene::for_view(View::sized(cols, rows))
        .frame_mut()
        .take_changes()
        .is_some()
}

#[test]
fn a_small_scene_does_not_track_and_a_large_one_does() {
    assert!(!tracked(136, 40));
    assert!(!tracked(204, 60));
    assert!(tracked(408, 120));
}

#[test]
fn the_rule_turns_at_30000_cells() {
    assert!(tracks(&View::sized(300, 100)));
    assert!(!tracks(&View::sized(299, 100)));
    assert!(!tracks(&View::sized(300, 99)));
}
