//! The flight, the pictures and the tower's mask as they were judged, each as one number: a
//! changed constant or operator anywhere in them changes it. A change that is meant moves the
//! number with it, after the gallery has been looked at.

use std::hash::{DefaultHasher, Hash, Hasher};

use super::tests::{looks, six_then_none, story};
use super::tower::Tower;
use super::{Pictures, Pose};
use crate::world::geo::View;

#[test]
fn the_flight_is_the_one_judged() {
    let mut hash = DefaultHasher::new();
    for (_, poses) in story(&View::sized(136, 40), &six_then_none, 2200) {
        for (slot, pose) in poses {
            let look = format!("{:?}", pose.look);
            (slot, pose.at, look, pose.far, pose.floor).hash(&mut hash);
        }
    }
    assert_eq!(hash.finish(), 17_235_496_718_011_231_411);
}

#[test]
fn the_pictures_are_the_ones_judged() {
    let view = View::sized(136, 40);
    let mut hash = DefaultHasher::new();
    for look in looks() {
        let pose = Pose {
            at: (100, 60),
            look,
            far: false,
            floor: None,
        };
        let owl = Pictures::default().of(&view, 0, pose).unwrap();
        (owl.at, owl.picture.width, &owl.picture.rgba[..]).hash(&mut hash);
    }
    assert_eq!(hash.finish(), 6_545_730_053_486_382_892);
}

#[test]
fn the_tower_covers_the_pixels_judged() {
    let view = View::sized(136, 40);
    let tower = Tower::of(&view);
    let mut hash = DefaultHasher::new();
    for y in 0..view.h {
        for x in 0..view.w {
            tower.covers(x, y).hash(&mut hash);
        }
    }
    (tower.peak(), tower.foot()).hash(&mut hash);
    assert_eq!(hash.finish(), 7_417_796_168_203_620_422);
}
