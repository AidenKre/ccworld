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

#[test]
fn still_snow_leaves_open_sky_blocks_clean_until_the_level_changes() {
    let view = View::sized(300, 100);
    let mut scene = Scene::for_view(view);
    let input = SceneInput {
        t_ms: 2_000,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice: 0,
    };
    scene.paint(&input);
    let mut bare = Scene::for_view(view);
    bare.set_snow(Snow::Off);
    bare.paint(&input);
    let bare_seen = bare.frame_mut().take_changes();
    bare.paint(&input);
    let ordinary = bare.frame().changes(bare_seen).unwrap();
    let block_at = |x, y| {
        (
            usize::try_from(y / 4).unwrap(),
            usize::try_from(x / 8).unwrap(),
        )
    };
    let blocks: Vec<_> = scene
        .flake_log()
        .iter()
        .copied()
        .filter(|&(x, y, _)| scene.frame().get(x, y) != bare.frame().get(x, y))
        .map(|(x, y, _)| block_at(x, y))
        .filter(|&(row, block)| !ordinary.block(row, block))
        .collect();
    assert_ne!(
        blocks.len(),
        0,
        "the snow touched no block of the ordinary frame"
    );
    let seen = scene.frame_mut().take_changes();
    let snowy = scene.frame().clone();
    scene.paint(&input);
    assert_eq!(scene.frame(), &snowy);
    let changes = scene.frame().changes(seen).unwrap();
    assert!(
        blocks
            .iter()
            .all(|&(row, block)| !changes.block(row, block))
    );

    let seen = scene.frame_mut().take_changes();
    scene.set_snow(Snow::Off);
    scene.paint(&input);
    assert_eq!(scene.frame(), bare.frame());
    let changes = scene.frame().changes(seen).unwrap();
    assert!(blocks.iter().all(|&(row, block)| changes.block(row, block)));
}
