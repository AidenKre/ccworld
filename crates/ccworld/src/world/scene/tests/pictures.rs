//! Tests for a scene whose ships are handed out as pictures and left out of its frame.

use super::*;
use crate::world::fleet_draw::{HULL, Piece};
use crate::world::geo::LIGHT;
use crate::world::wharfman::paint_prints;

/// The hull's picture of the ship `key` among `pieces`.
fn hull(pieces: &[Piece], key: u64) -> Piece {
    pieces
        .iter()
        .find(|p| p.key == (key, HULL))
        .unwrap()
        .clone()
}

#[test]
fn a_scene_paints_its_ships_until_it_is_asked_for_their_pictures() {
    let mut scene = Scene::new(1);
    let ships = two_ships(scene.view());
    let empty = quiet(&mut scene, 0);
    let painted = scene.paint(&input(0, &ships)).0.clone();
    assert_eq!(scene.pieces(), []);
    scene.set_pictures(true);
    let bare = scene.paint(&input(0, &ships)).0.clone();
    // The rack is a picture then too, so the wakes are told against an empty sea without it.
    let mut other = Scene::new(1);
    other.set_pictures(true);
    let empty_bare = quiet(&mut other, 0);
    let keys: Vec<(u64, u32)> = scene.pieces().iter().map(|p| p.key).collect();
    assert_eq!(keys, [(2, HULL), (1, HULL)], "the farther ship first");
    // The wakes are still on the water; the hulls, sails and lights are not.
    let (ships_px, wakes) = (
        changed(&empty, &painted).len(),
        changed(&empty_bare, &bare).len(),
    );
    assert!(wakes > 20 && wakes * 5 < ships_px, "{wakes} of {ships_px}");
    scene.set_pictures(false);
    let again = scene.paint(&input(0, &ships)).0.clone();
    assert_eq!(changed(&again, &painted), []);
    assert_eq!(scene.pieces(), []);
}

#[test]
fn the_beam_lights_the_picture_of_the_ship_it_rests_on_once_it_is_there() {
    let mut scene = Scene::new(1);
    scene.set_pictures(true);
    let ships = two_ships(scene.view());
    let lit = |scene: &mut Scene, t_ms: u64, on: Option<usize>| {
        let mut i = input(t_ms, &ships);
        i.spotlight = on;
        scene.paint(&i);
        scene.pieces().to_vec()
    };
    let dark = lit(&mut scene, 0, None);
    // A first target is lit at once.
    let first = lit(&mut scene, 0, Some(0));
    assert_ne!(hull(&first, 1).picture, hull(&dark, 1).picture);
    assert_eq!(
        hull(&first, 2),
        hull(&dark, 2),
        "the other ship stays as it was"
    );
    assert_eq!(hull(&first, 1).at, hull(&dark, 1).at);
    // The beam takes a second to glide to the next: until it is there, neither is lit.
    let gliding = lit(&mut scene, 400, Some(1));
    assert_eq!(hull(&gliding, 1).picture, hull(&dark, 1).picture);
    assert_eq!(hull(&gliding, 2).picture, hull(&dark, 2).picture);
    let there = lit(&mut scene, 1_400, Some(1));
    assert_ne!(hull(&there, 2).picture, hull(&dark, 2).picture);
    assert_eq!(hull(&there, 1).picture, hull(&dark, 1).picture);
    // The pool is on the cells as ever: the water round the lit ship is brighter.
    let spot = scene.beam_end().unwrap();
    let water = |scene: &Scene| luma(scene.frame().get(spot.0, spot.1).unwrap());
    let bright = water(&scene);
    lit(&mut scene, 1_400, None);
    assert!(bright > water(&scene) + 10, "{bright}");
}

impl Scene {
    /// How many footprints the next `paint` presses into the snow.
    pub(crate) fn pressed(&self) -> usize {
        self.prints.len()
    }
}

#[test]
fn footprints_lie_in_the_snow_from_the_next_frame_until_they_are_taken_back() {
    let mut scene = Scene::new(1);
    let bare = quiet(&mut scene, 0);
    let (x, y) = scene.view().to_screen(LIGHT.0, LIGHT.1);
    let prints = [(x + 4, y + 2, 256), (x + 6, y + 1, 128)];
    scene.set_prints(&prints);
    let marked = quiet(&mut scene, 0);
    let mut want = bare.clone();
    paint_prints(&mut want, &prints);
    assert_eq!(changed(&bare, &marked).len(), 2);
    assert_eq!(changed(&want, &marked), []);
    // The land kept from frame to frame is not marked.
    scene.set_prints(&prints[..1]);
    assert_eq!(changed(&bare, &quiet(&mut scene, 0)).len(), 1);
    scene.set_prints(&[]);
    assert_eq!(changed(&bare, &quiet(&mut scene, 0)), []);
}
